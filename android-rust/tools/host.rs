//! Emit just the Android component entry points, for conversion to DEX by SDK D8.
//! No application state here. The native methods are implemented under src/android.
use std::{env, fs, io, path::Path};

const HOST: &str = "fun/nightwell/music/Host";
const ACTIVITY: &str = "android/app/NativeActivity";
const NOW: &str = "fun/nightwell/music/Host$Now";
type Method = (&'static str, &'static str);
const RESULT: Method = ("result", "(IILandroid/content/Intent;)V");
const NAVIGATE: Method = ("navigate", "(Landroid/content/Intent;)V");
const COMMAND: Method = ("command", "(Ljava/lang/String;J)V");
const PROMOTE: Method = (
    "promote",
    "(Landroid/app/Service;Landroid/content/Intent;)V",
);
const UPDATE: Method = ("update", "(Landroid/content/Context;)V");
const INIT: Method = ("<init>", "()V");

fn main() -> io::Result<()> {
    use Op::*;
    let path = env::args_os().nth(1).expect("output directory");
    let dir = Path::new(&path);
    fs::create_dir_all(dir)?;

    let mut host = Class::new(HOST, ACTIVITY);
    host.method(
        STATIC,
        ("<clinit>", "()V"),
        1,
        0,
        &[
            Text("nightwell_android"),
            Static("java/lang/System", ("loadLibrary", "(Ljava/lang/String;)V")),
            Return,
        ],
    );
    for method in [RESULT, NAVIGATE, COMMAND, PROMOTE, UPDATE] {
        host.method(STATIC | NATIVE, method, 0, 0, &[]);
    }
    let result = ("onActivityResult", RESULT.1);
    host.method(
        PROTECTED,
        result,
        4,
        4,
        &[
            This,
            Int1,
            Int2,
            Ref3,
            Super(result),
            Int1,
            Int2,
            Ref3,
            Static(HOST, RESULT),
            Return,
        ],
    );
    let navigate = ("onNewIntent", NAVIGATE.1);
    host.method(
        PROTECTED,
        navigate,
        2,
        2,
        &[
            This,
            Ref1,
            Super(navigate),
            Ref1,
            Static(HOST, NAVIGATE),
            Return,
        ],
    );
    host.write(dir)?;

    // One observer per MediaPlayer. Late updates from an old stream cannot
    // modify the player which replaced it.
    let mut audio = Class::new("fun/nightwell/music/Host$Audio", "java/lang/Object");
    for (listener, method) in [
        (
            "android/media/MediaPlayer$OnBufferingUpdateListener",
            ("onBufferingUpdate", "(Landroid/media/MediaPlayer;I)V"),
        ),
        (
            "android/media/MediaPlayer$OnErrorListener",
            ("onError", "(Landroid/media/MediaPlayer;II)Z"),
        ),
        (
            "android/media/MediaPlayer$OnInfoListener",
            ("onInfo", "(Landroid/media/MediaPlayer;II)Z"),
        ),
        (
            "android/media/MediaPlayer$OnCompletionListener",
            ("onCompletion", "(Landroid/media/MediaPlayer;)V"),
        ),
    ] {
        audio.interfaces.push(audio.pool.class(listener));
        audio.method(PUBLIC | NATIVE, method, 0, 0, &[]);
    }
    for field in ["percent", "waiting", "finished", "failed"] {
        audio
            .fields
            .push([PUBLIC | 0x40, audio.pool.utf(field), audio.pool.utf("I"), 0]);
    }
    audio.write(dir)?;
    let mut editor = Class::new("fun/nightwell/music/Host$Editor", "java/lang/Object");
    editor.interfaces.push(
        editor
            .pool
            .class("android/widget/TextView$OnEditorActionListener"),
    );
    editor.method(
        PUBLIC | NATIVE,
        (
            "onEditorAction",
            "(Landroid/widget/TextView;ILandroid/view/KeyEvent;)Z",
        ),
        0,
        0,
        &[],
    );
    editor.fields.push([
        PUBLIC | 0x40,
        editor.pool.utf("action"),
        editor.pool.utf("I"),
        0,
    ]);
    editor.write(dir)?;

    let mut controls = Class::new(
        "fun/nightwell/music/Host$Controls",
        "android/media/session/MediaSession$Callback",
    );
    for (name, key) in [
        ("onPlay", "play"),
        ("onPause", "pause"),
        ("onSkipToNext", "next"),
        ("onSkipToPrevious", "prev"),
        ("onStop", "stop"),
    ] {
        controls.method(
            PUBLIC,
            (name, "()V"),
            3,
            1,
            &[Text(key), LongZero, Static(HOST, COMMAND), Return],
        );
    }
    controls.method(
        PUBLIC,
        ("onSeekTo", "(J)V"),
        3,
        3,
        &[Text("seek"), Long1, Static(HOST, COMMAND), Return],
    );
    controls.write(dir)?;

    let mut service = Class::new("fun/nightwell/music/Host$Playback", "android/app/Service");
    service.method(
        PUBLIC,
        ("onBind", "(Landroid/content/Intent;)Landroid/os/IBinder;"),
        1,
        2,
        &[Null, ReturnRef],
    );
    service.method(
        PUBLIC,
        ("onStartCommand", "(Landroid/content/Intent;II)I"),
        2,
        4,
        &[This, Ref1, Static(HOST, PROMOTE), StartNotSticky, ReturnInt],
    );
    service.write(dir)?;

    let mut now = Class::new(NOW, "android/appwidget/AppWidgetProvider");
    now.method(
        PUBLIC,
        (
            "onUpdate",
            "(Landroid/content/Context;Landroid/appwidget/AppWidgetManager;[I)V",
        ),
        1,
        4,
        &[Ref1, Static(HOST, UPDATE), Return],
    );
    now.write(dir)?;
    Class::new("fun/nightwell/music/Host$Quick", NOW).write(dir)
}

// Straight-line subset of JVMS §§4 and 6. All descriptors and constants are ASCII.
const PUBLIC: u16 = 1;
const PROTECTED: u16 = 4;
const STATIC: u16 = 8;
const NATIVE: u16 = 0x100;
enum Op {
    This,
    Ref1,
    Ref3,
    Int1,
    Int2,
    Long1,
    LongZero,
    Null,
    StartNotSticky,
    Return,
    ReturnInt,
    ReturnRef,
    Text(&'static str),
    Super(Method),
    Static(&'static str, Method),
}
type Bytes = Vec<u8>;
fn words(out: &mut Bytes, values: &[u16]) {
    for v in values {
        out.extend(v.to_be_bytes())
    }
}
fn size(n: usize) -> u16 {
    u16::try_from(n).expect("classfile limit")
}

#[derive(Default)]
struct Pool(Vec<Bytes>);
impl Pool {
    fn insert(&mut self, entry: Bytes) -> u16 {
        if let Some(i) = self.0.iter().position(|e| *e == entry) {
            return size(i + 1);
        }
        self.0.push(entry);
        size(self.0.len())
    }
    fn utf(&mut self, s: &str) -> u16 {
        assert!(s.is_ascii() && !s.contains('\0'));
        let mut b = vec![1];
        words(&mut b, &[size(s.len())]);
        b.extend(s.as_bytes());
        self.insert(b)
    }
    fn entry(&mut self, tag: u8, refs: &[u16]) -> u16 {
        let mut b = vec![tag];
        words(&mut b, refs);
        self.insert(b)
    }
    fn class(&mut self, name: &str) -> u16 {
        let i = self.utf(name);
        self.entry(7, &[i])
    }
    fn call(&mut self, owner: &str, (name, descriptor): Method) -> u16 {
        let class = self.class(owner);
        let pair = [self.utf(name), self.utf(descriptor)];
        let signature = self.entry(12, &pair);
        self.entry(10, &[class, signature])
    }
}
struct Class {
    name: &'static str,
    parent: &'static str,
    pool: Pool,
    methods: Vec<Bytes>,
    interfaces: Vec<u16>,
    fields: Vec<[u16; 4]>,
}
impl Class {
    fn new(name: &'static str, parent: &'static str) -> Self {
        let mut c = Self {
            name,
            parent,
            pool: Pool::default(),
            methods: vec![],
            interfaces: vec![],
            fields: vec![],
        };
        c.method(PUBLIC, INIT, 1, 1, &[Op::This, Op::Super(INIT), Op::Return]);
        c
    }
    fn method(&mut self, flags: u16, (name, sig): Method, stack: u16, locals: u16, ops: &[Op]) {
        use Op::*;
        let pool = &mut self.pool;
        let mut m = vec![];
        assert_eq!(flags & NATIVE != 0, ops.is_empty());
        words(
            &mut m,
            &[
                flags,
                pool.utf(name),
                pool.utf(sig),
                u16::from(!ops.is_empty()),
            ],
        );
        if !ops.is_empty() {
            let mut code = vec![];
            for op in ops {
                let (opcode, operand) = match *op {
                    Text(s) => {
                        let i = pool.utf(s);
                        (0x13, Some(pool.entry(8, &[i])))
                    }
                    Static(owner, method) => (0xb8, Some(pool.call(owner, method))),
                    Super(method) => (0xb7, Some(pool.call(self.parent, method))),
                    This => (0x2a, None),
                    Ref1 => (0x2b, None),
                    Ref3 => (0x2d, None),
                    Int1 => (0x1b, None),
                    Int2 => (0x1c, None),
                    Long1 => (0x1f, None),
                    LongZero => (0x09, None),
                    Null => (0x01, None),
                    StartNotSticky => (0x05, None),
                    Return => (0xb1, None),
                    ReturnInt => (0xac, None),
                    ReturnRef => (0xb0, None),
                };
                code.push(opcode);
                if let Some(i) = operand {
                    words(&mut code, &[i]);
                }
            }
            // Code attribute, no exception handlers or nested attributes.
            words(&mut m, &[pool.utf("Code")]);
            m.extend((12 + u32::from(size(code.len()))).to_be_bytes());
            words(&mut m, &[stack, locals, 0, size(code.len())]);
            m.extend(code);
            words(&mut m, &[0, 0]);
        }
        self.methods.push(m);
    }
    fn write(mut self, dir: &Path) -> io::Result<()> {
        let this = self.pool.class(self.name);
        let parent = self.pool.class(self.parent);
        let mut out = 0xcafebabeu32.to_be_bytes().to_vec();
        words(&mut out, &[0, 52, size(self.pool.0.len() + 1)]);
        for entry in self.pool.0 {
            out.extend(entry);
        }
        words(
            &mut out,
            &[PUBLIC | 0x20, this, parent, size(self.interfaces.len())],
        );
        words(&mut out, &self.interfaces);
        words(&mut out, &[size(self.fields.len())]);
        for field in self.fields {
            words(&mut out, &field);
        }
        words(&mut out, &[size(self.methods.len())]);
        for method in self.methods {
            out.extend(method);
        }
        words(&mut out, &[0]);
        let base = self.name.rsplit('/').next().unwrap();
        fs::write(dir.join(format!("{base}.class")), out)
    }
}

// Inspect the actual instructions after D8. A native symbol may be present even if
// a changed Android callback never calls it or sends the wrong media command.
#[test]
fn dex_forwards_framework_events() {
    let output = std::process::Command::new(
        Path::new(&env::var_os("ANDROID_HOME").unwrap()).join("build-tools/36.0.0/dexdump"),
    )
    .args(["-d", "target/dex/classes.dex"])
    .output()
    .unwrap();
    assert!(output.status.success());
    let dump = String::from_utf8(output.stdout).unwrap();
    let method = |name: &str| {
        dump.split("name          : '")
            .find(|body| body.split_once('\'').is_some_and(|(n, _)| n == name))
            .unwrap_or_else(|| panic!("missing method {name}"))
    };
    for (name, key) in [
        ("onPlay", "play"),
        ("onPause", "pause"),
        ("onSeekTo", "seek"),
        ("onSkipToNext", "next"),
        ("onSkipToPrevious", "prev"),
        ("onStop", "stop"),
    ] {
        let body = method(name);
        assert!(body.contains(&format!("\"{key}\"")), "{name}");
        assert!(
            body.contains("Host;.command:(Ljava/lang/String;J)V"),
            "{name}"
        );
    }
    for (name, hook) in [
        ("onActivityResult", RESULT),
        ("onNewIntent", NAVIGATE),
        ("onStartCommand", PROMOTE),
        ("onUpdate", UPDATE),
    ] {
        let body = method(name);
        let target = format!("Host;.{}:{}", hook.0, hook.1);
        assert!(body.contains(&target), "{name}");
        if hook == RESULT || hook == NAVIGATE {
            assert!(
                body.split_once(&target).unwrap().0.contains("invoke-super"),
                "{name}"
            );
        }
    }
    for hook in ["onBufferingUpdate", "onInfo", "onCompletion"] {
        assert!(method(hook).contains("NATIVE"));
    }
    assert!(method("<clinit>").contains("System;.loadLibrary:"));
}
