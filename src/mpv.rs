//! The part of libmpv's client API that Glissade uses, loaded from beside the executable.
//!
//! Changes are sent without waiting: the UI thread also draws the video, and mpv may
//! be waiting for that while it holds its core lock.
use libloading::Library;
use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::Path,
    ptr,
};

pub type Raw = *mut c_void;

const FORMAT_FLAG: c_int = 3;
const FORMAT_INT64: c_int = 4;
const FORMAT_DOUBLE: c_int = 5;
const FORMAT_STRING: c_int = 1;
const FORMAT_NODE: c_int = 6;
const FORMAT_ARRAY: c_int = 7;
const FORMAT_MAP: c_int = 8;
const EVENT_NONE: c_int = 0;
const EVENT_COMMAND_REPLY: c_int = 5;
const EVENT_END_FILE: c_int = 7;
const EVENT_FILE_LOADED: c_int = 8;
const EVENT_PLAYBACK_RESTART: c_int = 21;
const EVENT_PROPERTY_CHANGE: c_int = 22;
const END_FILE_ERROR: c_int = 4;

#[repr(C)]
struct RawEvent {
    id: c_int,
    error: c_int,
    userdata: u64,
    data: *const c_void,
}
#[repr(C)]
struct RawProperty {
    name: *const c_char,
    format: c_int,
    data: *const c_void,
}
#[repr(C)]
struct RawReply {
    result: RawNode,
}
#[repr(C)]
struct RawEndFile {
    reason: c_int,
    error: c_int,
}
#[repr(C)]
union RawValue {
    string: *const c_char,
    flag: c_int,
    int64: i64,
    double: f64,
    list: *const RawList,
}
#[repr(C)]
struct RawNode {
    value: RawValue,
    format: c_int,
}
#[repr(C)]
struct RawList {
    count: c_int,
    values: *const RawNode,
    keys: *const *const c_char,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    None,
    Text(String),
    Flag(bool),
    Number(f64),
    List(Vec<Value>),
    Map(HashMap<String, Value>),
}

impl Value {
    pub fn number(&self) -> Option<f64> {
        match self {
            Value::Number(number) => Some(*number),
            _ => None,
        }
    }
    pub fn flag(&self) -> bool {
        matches!(self, Value::Flag(true))
    }
    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }
    pub fn list(&self) -> &[Value] {
        match self {
            Value::List(list) => list,
            _ => &[],
        }
    }
    pub fn get(&self, key: &str) -> &Value {
        match self {
            Value::Map(map) => map.get(key).unwrap_or(&Value::None),
            _ => &Value::None,
        }
    }
}

pub enum Event {
    Loaded,
    /// A picture is shown after opening or seeking.
    Restarted,
    Failed(String),
    Changed(String, Value),
    /// Why a command from `ask` did not work, or nothing.
    Answered(Option<String>),
    /// The bounds that `measure` asked for.
    Measured(Value),
    /// The text that `expand` asked for.
    Expanded(Value),
}

unsafe fn text(pointer: *const c_char) -> String {
    if pointer.is_null() {
        return String::new();
    }
    // SAFETY: mpv passes NUL-terminated strings.
    unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned()
}

unsafe fn value(node: &RawNode) -> Value {
    // SAFETY: the format says which member is set, and lists hold `count` entries.
    unsafe {
        match node.format {
            FORMAT_STRING => Value::Text(text(node.value.string)),
            FORMAT_FLAG => Value::Flag(node.value.flag != 0),
            FORMAT_INT64 => Value::Number(node.value.int64 as f64),
            FORMAT_DOUBLE => Value::Number(node.value.double),
            FORMAT_ARRAY => {
                let list = &*node.value.list;
                Value::List(
                    (0..list.count as usize)
                        .map(|index| value(&*list.values.add(index)))
                        .collect(),
                )
            }
            FORMAT_MAP => {
                let list = &*node.value.list;
                Value::Map(
                    (0..list.count as usize)
                        .map(|index| (text(*list.keys.add(index)), value(&*list.values.add(index))))
                        .collect(),
                )
            }
            _ => Value::None,
        }
    }
}

macro_rules! api {
    ($($name:ident: fn($($argument:ty),*) $(-> $result:ty)?;)*) => {
        pub struct Api {
            $(pub $name: unsafe extern "C" fn($($argument),*) $(-> $result)?,)*
            _library: Library,
        }
        impl Api {
            fn load(path: &Path) -> Result<Self, libloading::Error> {
                // SAFETY: the signatures below are those of libmpv's headers.
                unsafe {
                    let library = Library::new(path)?;
                    Ok(Self {
                        $($name: *library.get(concat!(stringify!($name), "\0").as_bytes())?,)*
                        _library: library,
                    })
                }
            }
        }
    };
}

api! {
    mpv_create: fn() -> Raw;
    mpv_initialize: fn(Raw) -> c_int;
    mpv_terminate_destroy: fn(Raw);
    mpv_error_string: fn(c_int) -> *const c_char;
    mpv_set_option_string: fn(Raw, *const c_char, *const c_char) -> c_int;
    mpv_set_property_string: fn(Raw, *const c_char, *const c_char) -> c_int;
    mpv_get_property_string: fn(Raw, *const c_char) -> *mut c_char;
    mpv_free: fn(*mut c_void);
    mpv_command_async: fn(Raw, u64, *const *const c_char) -> c_int;
    mpv_observe_property: fn(Raw, u64, *const c_char, c_int) -> c_int;
    mpv_wait_event: fn(Raw, f64) -> *const c_void;
    mpv_set_wakeup_callback: fn(Raw, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void);
    mpv_render_context_create: fn(*mut Raw, Raw, *const crate::video::Param) -> c_int;
    mpv_render_context_set_update_callback: fn(Raw, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void);
    mpv_render_context_update: fn(Raw) -> u64;
    mpv_render_context_render: fn(Raw, *const crate::video::Param) -> c_int;
    mpv_render_context_report_swap: fn(Raw);
    mpv_render_context_free: fn(Raw);
}

pub struct Mpv {
    pub api: Api,
    pub handle: Raw,
}

impl Mpv {
    pub fn new(
        library: &Path,
        options: &[(&str, &str)],
        observed: &[&str],
        wake: unsafe extern "C" fn(*mut c_void),
        wake_target: *mut c_void,
    ) -> Result<Self, String> {
        let api = Api::load(library).map_err(|error| error.to_string())?;
        // SAFETY: the handle is checked before it is used.
        let handle = unsafe { (api.mpv_create)() };
        if handle.is_null() {
            return Err("mpv_create failed".into());
        }
        let mpv = Self { api, handle };
        for (name, option) in options {
            let (name_c, option) = (c(name), c(option));
            // SAFETY: valid handle and strings.
            mpv.check(unsafe {
                (mpv.api.mpv_set_option_string)(handle, name_c.as_ptr(), option.as_ptr())
            })
            .map_err(|error| format!("{name}: {error}"))?;
        }
        // SAFETY: valid handle; the callback only posts to the event loop.
        unsafe {
            mpv.check((mpv.api.mpv_initialize)(handle))?;
            for name in observed {
                mpv.observe(name);
            }
            (mpv.api.mpv_set_wakeup_callback)(handle, Some(wake), wake_target);
        }
        Ok(mpv)
    }

    /// Reports a property now and whenever it changes.
    pub fn observe(&self, name: &str) {
        let name = c(name);
        // SAFETY: valid handle and string.
        unsafe { (self.api.mpv_observe_property)(self.handle, 0, name.as_ptr(), FORMAT_NODE) };
    }

    pub fn check(&self, code: c_int) -> Result<(), String> {
        if code >= 0 {
            return Ok(());
        }
        // SAFETY: mpv returns a static string for every code.
        Err(unsafe { text((self.api.mpv_error_string)(code)) })
    }

    pub fn command(&self, arguments: &[&str]) {
        self.send(0, arguments);
    }

    /// A command whose end is reported as `Event::Answered`.
    pub fn ask(&self, arguments: &[&str]) {
        self.send(1, arguments);
    }

    /// Asks how much room a line of ASS would take in a window 720 high. Nothing of it shows.
    pub fn measure(&self, line: &str) {
        let hidden = ["0", "720", "0", "yes", "yes"];
        let start = ["osd-overlay", "1", "ass-events", line];
        self.send(2, &[&start[..], &hidden].concat());
    }

    /// Asks for a text with the values of properties in it.
    pub fn expand(&self, text: &str) {
        self.send(3, &["expand-text", text]);
    }

    fn send(&self, tag: u64, arguments: &[&str]) {
        let arguments: Vec<_> = arguments.iter().map(|argument| c(argument)).collect();
        let mut pointers: Vec<_> = arguments.iter().map(|argument| argument.as_ptr()).collect();
        pointers.push(ptr::null());
        // SAFETY: mpv copies the NULL-terminated list before it returns.
        unsafe { (self.api.mpv_command_async)(self.handle, tag, pointers.as_ptr()) };
    }

    pub fn set(&self, name: &str, value: &str) {
        self.command(&["set", name, value]);
    }

    /// Has set it on return. Waits for mpv's core, so only while mpv cannot draw.
    pub fn set_now(&self, name: &str, value: &str) -> Result<(), String> {
        let (name, value) = (c(name), c(value));
        // SAFETY: mpv copies both strings before it returns.
        self.check(unsafe {
            (self.api.mpv_set_property_string)(self.handle, name.as_ptr(), value.as_ptr())
        })
    }

    /// Waits for mpv's core, so not for the thread of the window but in tests.
    pub fn read(&self, name: &str) -> String {
        let name = c(name);
        // SAFETY: the returned string is copied, then freed once.
        unsafe {
            let pointer = (self.api.mpv_get_property_string)(self.handle, name.as_ptr());
            let result = text(pointer);
            (self.api.mpv_free)(pointer.cast());
            result
        }
    }

    pub fn next_event(&self) -> Option<Event> {
        loop {
            // SAFETY: an event stays valid until the next call, and is copied before it.
            unsafe {
                let event = &*(self.api.mpv_wait_event)(self.handle, 0.).cast::<RawEvent>();
                match event.id {
                    EVENT_NONE => return None,
                    EVENT_FILE_LOADED => return Some(Event::Loaded),
                    EVENT_PLAYBACK_RESTART => return Some(Event::Restarted),
                    EVENT_COMMAND_REPLY if event.userdata == 1 => {
                        return Some(Event::Answered(
                            (event.error < 0)
                                .then(|| text((self.api.mpv_error_string)(event.error))),
                        ));
                    }
                    EVENT_COMMAND_REPLY if event.userdata >= 2 && event.error >= 0 => {
                        let reply = value(&(*event.data.cast::<RawReply>()).result);
                        return Some(if event.userdata == 2 {
                            Event::Measured(reply)
                        } else {
                            Event::Expanded(reply)
                        });
                    }
                    EVENT_END_FILE => {
                        let end = &*event.data.cast::<RawEndFile>();
                        if end.reason == END_FILE_ERROR {
                            return Some(Event::Failed(text((self.api.mpv_error_string)(
                                end.error,
                            ))));
                        }
                    }
                    EVENT_PROPERTY_CHANGE => {
                        let property = &*event.data.cast::<RawProperty>();
                        let value = if property.format == FORMAT_NODE && !property.data.is_null() {
                            value(&*property.data.cast::<RawNode>())
                        } else {
                            Value::None
                        };
                        return Some(Event::Changed(text(property.name), value));
                    }
                    _ => {}
                }
            }
        }
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        // SAFETY: the render context is freed before this, and the handle is not used again.
        unsafe {
            (self.api.mpv_set_wakeup_callback)(self.handle, None, ptr::null_mut());
            (self.api.mpv_terminate_destroy)(self.handle);
        }
    }
}

fn c(text: &str) -> CString {
    CString::new(text.replace('\0', "")).expect("NUL bytes were removed")
}
