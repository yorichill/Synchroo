//! A small, safe reader for Python pickles (protocols 2 to 5).
//!
//! It is enough to read Archipelago's `.archipelago` files. Nothing is ever
//! executed: a class reference is kept as a name, and building an instance
//! (`REDUCE`, `NEWOBJ`, `BUILD`) only records the class and its arguments.
//! The result converts to JSON with [`Value::to_json`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Debug, Clone)]
pub enum Value {
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Bytes(Vec<u8>),
    Tuple(Vec<Value>),
    List(Rc<RefCell<Vec<Value>>>),
    Dict(Rc<RefCell<Vec<(Value, Value)>>>),
    Set(Rc<RefCell<Vec<Value>>>),
    /// A class or function reference: `module.name`.
    Global(String, String),
    /// An instance built from a class: its constructor arguments and its state.
    Object(Rc<RefCell<Object>>),
}

#[derive(Debug, Clone)]
pub struct Object {
    pub module: String,
    pub name: String,
    pub args: Vec<Value>,
    pub state: Option<Value>,
}

impl Value {
    fn list(v: Vec<Value>) -> Self {
        Value::List(Rc::new(RefCell::new(v)))
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            Value::Bool(b) => Some(*b as i64),
            Value::Object(o) => {
                // enum.IntFlag / IntEnum pickled as `Class(value)`
                let o = o.borrow();
                match o.args.as_slice() {
                    [v] => v.as_int(),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<String> {
        match self {
            Value::Str(s) => Some(s.clone()),
            _ => None,
        }
    }

    /// Items of a tuple, list or set.
    pub fn items(&self) -> Option<Vec<Value>> {
        match self {
            Value::Tuple(v) => Some(v.clone()),
            Value::List(v) | Value::Set(v) => Some(v.borrow().clone()),
            Value::Object(o) => {
                // a NamedTuple is pickled as `Class(*fields)`
                let o = o.borrow();
                Some(o.args.clone())
            }
            _ => None,
        }
    }

    /// Entries of a dict (or of a `collections.Counter`).
    pub fn entries(&self) -> Option<Vec<(Value, Value)>> {
        match self {
            Value::Dict(d) => Some(d.borrow().clone()),
            Value::Object(o) => {
                let o = o.borrow();
                o.args.first().and_then(|a| a.entries())
            }
            _ => None,
        }
    }

    /// Look up a string key in a dict.
    pub fn get(&self, key: &str) -> Option<Value> {
        self.entries()?
            .into_iter()
            .find(|(k, _)| matches!(k, Value::Str(s) if s == key))
            .map(|(_, v)| v)
    }

    /// Convert to JSON the way Archipelago's own encoder would: tuples and sets
    /// become arrays, dict keys become strings, enum values become their value.
    pub fn to_json(&self) -> serde_json::Value {
        use serde_json::Value as J;
        match self {
            Value::None => J::Null,
            Value::Bool(b) => J::Bool(*b),
            Value::Int(i) => J::from(*i),
            Value::Float(f) => serde_json::Number::from_f64(*f)
                .map(J::Number)
                .unwrap_or(J::Null),
            Value::Str(s) => J::String(s.clone()),
            Value::Bytes(b) => J::Array(b.iter().map(|x| J::from(*x)).collect()),
            Value::Tuple(v) => J::Array(v.iter().map(Value::to_json).collect()),
            Value::List(v) | Value::Set(v) => {
                J::Array(v.borrow().iter().map(Value::to_json).collect())
            }
            Value::Dict(d) => J::Object(
                d.borrow()
                    .iter()
                    .map(|(k, v)| (key_string(k), v.to_json()))
                    .collect(),
            ),
            Value::Global(m, n) => J::String(format!("{m}.{n}")),
            Value::Object(o) => {
                let o = o.borrow();
                if let Some(state) = &o.state {
                    // Option objects keep their value in their state.
                    if let Some(v) = state.get("value") {
                        return v.to_json();
                    }
                    return state.to_json();
                }
                match o.args.as_slice() {
                    [] => J::Null,
                    [single] => single.to_json(),
                    many => J::Array(many.iter().map(Value::to_json).collect()),
                }
            }
        }
    }
}

fn key_string(k: &Value) -> String {
    match k {
        Value::Str(s) => s.clone(),
        Value::Int(i) => i.to_string(),
        Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        Value::None => "null".to_string(),
        Value::Float(f) => f.to_string(),
        other => other.to_json().to_string(),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PickleError {
    #[error("pickle ended early")]
    Eof,
    #[error("unsupported pickle opcode 0x{0:02x} at byte {1}")]
    Opcode(u8, usize),
    #[error("malformed pickle: {0}")]
    Malformed(&'static str),
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], PickleError> {
        let end = self.pos.checked_add(n).ok_or(PickleError::Eof)?;
        let s = self.data.get(self.pos..end).ok_or(PickleError::Eof)?;
        self.pos = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, PickleError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, PickleError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, PickleError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, PickleError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn line(&mut self) -> Result<String, PickleError> {
        let rest = &self.data[self.pos..];
        let n = rest
            .iter()
            .position(|b| *b == b'\n')
            .ok_or(PickleError::Eof)?;
        let s = String::from_utf8_lossy(&rest[..n]).into_owned();
        self.pos += n + 1;
        Ok(s)
    }
    fn string(&mut self, n: usize) -> Result<String, PickleError> {
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
}

fn long_from_le(bytes: &[u8]) -> Result<Value, PickleError> {
    if bytes.is_empty() {
        return Ok(Value::Int(0));
    }
    if bytes.len() > 8 {
        return Err(PickleError::Malformed("integer larger than 64 bits"));
    }
    let negative = bytes[bytes.len() - 1] & 0x80 != 0;
    let mut buf = if negative { [0xffu8; 8] } else { [0u8; 8] };
    buf[..bytes.len()].copy_from_slice(bytes);
    Ok(Value::Int(i64::from_le_bytes(buf)))
}

/// Read one pickle.
pub fn loads(data: &[u8]) -> Result<Value, PickleError> {
    let mut r = Reader { data, pos: 0 };
    let mut stack: Vec<Value> = Vec::new();
    let mut marks: Vec<usize> = Vec::new();
    let mut memo: HashMap<u32, Value> = HashMap::new();

    fn pop(stack: &mut Vec<Value>) -> Result<Value, PickleError> {
        stack.pop().ok_or(PickleError::Malformed("stack underflow"))
    }
    fn pop_mark(stack: &mut Vec<Value>, marks: &mut Vec<usize>) -> Result<Vec<Value>, PickleError> {
        let m = marks.pop().ok_or(PickleError::Malformed("missing mark"))?;
        if m > stack.len() {
            return Err(PickleError::Malformed("mark above stack"));
        }
        Ok(stack.split_off(m))
    }
    fn top(stack: &mut [Value]) -> Result<&mut Value, PickleError> {
        stack
            .last_mut()
            .ok_or(PickleError::Malformed("stack underflow"))
    }
    fn instantiate(class: Value, args: Vec<Value>) -> Result<Value, PickleError> {
        let (module, name) = match class {
            Value::Global(m, n) => (m, n),
            _ => return Err(PickleError::Malformed("instance of a non-class")),
        };
        // builtins rebuilt as plain values
        match (module.as_str(), name.as_str()) {
            ("builtins", "set") | ("builtins", "frozenset") => {
                let items = args.first().and_then(|a| a.items()).unwrap_or_default();
                return Ok(Value::Set(Rc::new(RefCell::new(items))));
            }
            ("builtins", "list") => {
                let items = args.first().and_then(|a| a.items()).unwrap_or_default();
                return Ok(Value::list(items));
            }
            ("builtins", "tuple") => {
                let items = args.first().and_then(|a| a.items()).unwrap_or_default();
                return Ok(Value::Tuple(items));
            }
            ("builtins", "dict") | ("collections", "OrderedDict") | ("collections", "Counter") => {
                let entries = args.first().and_then(|a| a.entries()).unwrap_or_default();
                return Ok(Value::Dict(Rc::new(RefCell::new(entries))));
            }
            _ => {}
        }
        Ok(Value::Object(Rc::new(RefCell::new(Object {
            module,
            name,
            args,
            state: None,
        }))))
    }

    loop {
        let at = r.pos;
        let op = r.u8()?;
        match op {
            0x80 => {
                r.u8()?; // PROTO
            }
            0x95 => {
                r.u64()?; // FRAME
            }
            b'.' => return pop(&mut stack), // STOP
            b'(' => marks.push(stack.len()),
            b'0' => {
                pop(&mut stack)?;
            }
            b'1' => {
                pop_mark(&mut stack, &mut marks)?;
            }
            b'2' => {
                let v = top(&mut stack)?.clone();
                stack.push(v);
            }
            b'N' => stack.push(Value::None),
            0x88 => stack.push(Value::Bool(true)),
            0x89 => stack.push(Value::Bool(false)),
            b'J' => stack.push(Value::Int(r.u32()? as i32 as i64)),
            b'K' => stack.push(Value::Int(r.u8()? as i64)),
            b'M' => stack.push(Value::Int(r.u16()? as i64)),
            0x8a => {
                let n = r.u8()? as usize;
                stack.push(long_from_le(r.take(n)?)?);
            }
            0x8b => {
                let n = r.u32()? as usize;
                stack.push(long_from_le(r.take(n)?)?);
            }
            b'I' => {
                let line = r.line()?;
                stack.push(match line.as_str() {
                    "01" => Value::Bool(true),
                    "00" => Value::Bool(false),
                    s => Value::Int(s.parse().map_err(|_| PickleError::Malformed("INT"))?),
                });
            }
            b'L' => {
                let line = r.line()?;
                let s = line.trim_end_matches('L');
                stack.push(Value::Int(
                    s.parse().map_err(|_| PickleError::Malformed("LONG"))?,
                ));
            }
            b'G' => stack.push(Value::Float(f64::from_be_bytes(
                r.take(8)?.try_into().unwrap(),
            ))),
            0x8c => {
                let n = r.u8()? as usize;
                stack.push(Value::Str(r.string(n)?));
            }
            b'X' => {
                let n = r.u32()? as usize;
                stack.push(Value::Str(r.string(n)?));
            }
            0x8d => {
                let n = r.u64()? as usize;
                stack.push(Value::Str(r.string(n)?));
            }
            b'C' => {
                let n = r.u8()? as usize;
                stack.push(Value::Bytes(r.take(n)?.to_vec()));
            }
            b'B' => {
                let n = r.u32()? as usize;
                stack.push(Value::Bytes(r.take(n)?.to_vec()));
            }
            0x8e | 0x96 => {
                let n = r.u64()? as usize;
                stack.push(Value::Bytes(r.take(n)?.to_vec()));
            }
            b']' => stack.push(Value::list(Vec::new())),
            b'l' => {
                let items = pop_mark(&mut stack, &mut marks)?;
                stack.push(Value::list(items));
            }
            b'a' => {
                let v = pop(&mut stack)?;
                match top(&mut stack)? {
                    Value::List(l) => l.borrow_mut().push(v),
                    _ => return Err(PickleError::Malformed("APPEND to a non-list")),
                }
            }
            b'e' => {
                let items = pop_mark(&mut stack, &mut marks)?;
                match top(&mut stack)? {
                    Value::List(l) => l.borrow_mut().extend(items),
                    _ => return Err(PickleError::Malformed("APPENDS to a non-list")),
                }
            }
            b')' => stack.push(Value::Tuple(Vec::new())),
            b't' => {
                let items = pop_mark(&mut stack, &mut marks)?;
                stack.push(Value::Tuple(items));
            }
            0x85..=0x87 => {
                let n = (op - 0x84) as usize;
                if stack.len() < n {
                    return Err(PickleError::Malformed("stack underflow"));
                }
                let items = stack.split_off(stack.len() - n);
                stack.push(Value::Tuple(items));
            }
            b'}' => stack.push(Value::Dict(Rc::new(RefCell::new(Vec::new())))),
            b'd' => {
                let items = pop_mark(&mut stack, &mut marks)?;
                let mut entries = Vec::with_capacity(items.len() / 2);
                let mut it = items.into_iter();
                while let (Some(k), Some(v)) = (it.next(), it.next()) {
                    entries.push((k, v));
                }
                stack.push(Value::Dict(Rc::new(RefCell::new(entries))));
            }
            b's' => {
                let v = pop(&mut stack)?;
                let k = pop(&mut stack)?;
                match top(&mut stack)? {
                    Value::Dict(d) => d.borrow_mut().push((k, v)),
                    _ => return Err(PickleError::Malformed("SETITEM on a non-dict")),
                }
            }
            b'u' => {
                let items = pop_mark(&mut stack, &mut marks)?;
                match top(&mut stack)? {
                    Value::Dict(d) => {
                        let mut d = d.borrow_mut();
                        let mut it = items.into_iter();
                        while let (Some(k), Some(v)) = (it.next(), it.next()) {
                            d.push((k, v));
                        }
                    }
                    _ => return Err(PickleError::Malformed("SETITEMS on a non-dict")),
                }
            }
            0x8f => stack.push(Value::Set(Rc::new(RefCell::new(Vec::new())))),
            0x90 => {
                let items = pop_mark(&mut stack, &mut marks)?;
                match top(&mut stack)? {
                    Value::Set(s) => s.borrow_mut().extend(items),
                    _ => return Err(PickleError::Malformed("ADDITEMS on a non-set")),
                }
            }
            0x91 => {
                let items = pop_mark(&mut stack, &mut marks)?;
                stack.push(Value::Set(Rc::new(RefCell::new(items))));
            }
            0x94 => {
                let v = top(&mut stack)?.clone();
                memo.insert(memo.len() as u32, v);
            }
            b'q' => {
                let i = r.u8()? as u32;
                memo.insert(i, top(&mut stack)?.clone());
            }
            b'r' => {
                let i = r.u32()?;
                memo.insert(i, top(&mut stack)?.clone());
            }
            b'p' => {
                let i: u32 = r
                    .line()?
                    .parse()
                    .map_err(|_| PickleError::Malformed("PUT"))?;
                memo.insert(i, top(&mut stack)?.clone());
            }
            b'h' | b'j' | b'g' => {
                let i = match op {
                    b'h' => r.u8()? as u32,
                    b'j' => r.u32()?,
                    _ => r
                        .line()?
                        .parse()
                        .map_err(|_| PickleError::Malformed("GET"))?,
                };
                let v = memo
                    .get(&i)
                    .cloned()
                    .ok_or(PickleError::Malformed("unknown memo"))?;
                stack.push(v);
            }
            b'c' => {
                let module = r.line()?;
                let name = r.line()?;
                stack.push(Value::Global(module, name));
            }
            0x93 => {
                let name = pop(&mut stack)?
                    .as_str()
                    .ok_or(PickleError::Malformed("STACK_GLOBAL"))?;
                let module = pop(&mut stack)?
                    .as_str()
                    .ok_or(PickleError::Malformed("STACK_GLOBAL"))?;
                stack.push(Value::Global(module, name));
            }
            b'R' => {
                let args = pop(&mut stack)?
                    .items()
                    .ok_or(PickleError::Malformed("REDUCE args"))?;
                let class = pop(&mut stack)?;
                stack.push(instantiate(class, args)?);
            }
            0x81 => {
                let args = pop(&mut stack)?
                    .items()
                    .ok_or(PickleError::Malformed("NEWOBJ args"))?;
                let class = pop(&mut stack)?;
                stack.push(instantiate(class, args)?);
            }
            0x92 => {
                pop(&mut stack)?; // kwargs
                let args = pop(&mut stack)?
                    .items()
                    .ok_or(PickleError::Malformed("NEWOBJ_EX args"))?;
                let class = pop(&mut stack)?;
                stack.push(instantiate(class, args)?);
            }
            b'b' => {
                let state = pop(&mut stack)?;
                match top(&mut stack)? {
                    Value::Object(o) => o.borrow_mut().state = Some(state),
                    Value::Dict(d) => {
                        if let Some(e) = state.entries() {
                            d.borrow_mut().extend(e);
                        }
                    }
                    _ => {}
                }
            }
            0x97 => {} // READONLY_BUFFER
            _ => return Err(PickleError::Opcode(op, at)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // pickle.dumps({"a": [1, -2, 70000, 2**40], (1, "x"): [3.5, None], "t": True}, 4)
    const SAMPLE: &[u8] = b"\x80\x04\x95<\x00\x00\x00\x00\x00\x00\x00}\x94(\x8c\x01a\x94]\x94(K\x01J\xfe\xff\xff\xffJp\x11\x01\x00\x8a\x06\x00\x00\x00\x00\x00\x01eK\x01\x8c\x01x\x94\x86\x94]\x94(G@\x0c\x00\x00\x00\x00\x00\x00Ne\x8c\x01t\x94\x88u.";

    #[test]
    fn reads_containers_and_numbers() {
        let v = loads(SAMPLE).unwrap();
        let a = v.get("a").unwrap().to_json();
        assert_eq!(a, serde_json::json!([1, -2, 70000, 1_099_511_627_776i64]));
        assert_eq!(v.get("t").unwrap().to_json(), serde_json::json!(true));
        assert_eq!(v.to_json()["[1,\"x\"]"], serde_json::json!([3.5, null]));
    }

    #[test]
    fn memo_shares_containers_filled_after_memoize() {
        // d = {"k": 5}; pickle.dumps([d, d], 4)
        let bytes =
            b"\x80\x04\x95\x10\x00\x00\x00\x00\x00\x00\x00]\x94(}\x94\x8c\x01k\x94K\x05sh\x01e.";
        let v = loads(bytes).unwrap();
        assert_eq!(v.to_json(), serde_json::json!([{"k": 5}, {"k": 5}]));
    }

    #[test]
    fn classes_are_recorded_not_run() {
        // pickle.dumps(NetUtils.NetworkSlot("Bob", "Elden Ring", NetUtils.SlotType(1)), 4)
        let bytes = b"\x80\x04\x95J\x00\x00\x00\x00\x00\x00\x00\x8c\x08NetUtils\x94\x8c\x0bNetworkSlot\x94\x93\x94(\x8c\x03Bob\x94\x8c\x0aElden Ring\x94h\x00\x8c\x08SlotType\x94\x93\x94K\x01\x85\x94R\x94)t\x94\x81\x94.";
        let v = loads(bytes).unwrap();
        let fields = v.items().unwrap();
        assert_eq!(fields[0].as_str().as_deref(), Some("Bob"));
        assert_eq!(fields[1].as_str().as_deref(), Some("Elden Ring"));
        assert_eq!(fields[2].as_int(), Some(1));
    }
}
