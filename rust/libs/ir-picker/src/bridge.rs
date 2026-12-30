// The native index, matcher and question share a single owner. There is
// no Rust reference to the internal buffers across a mutable matcher call.
#[cxx::bridge(namespace = "picker")]
pub(crate) mod ffi {
    // These external types generate static assertions against Beamhound.
    // Button and Group list only constants needed by the picker. Other
    // codes pass through CXX unchanged for classification and display.
    #[repr(i32)]
    enum QuestionKind {
        None,
        PressButton,
        Category,
        Brand,
        TestSend,
        PickRemote,
    }
    #[repr(i32)]
    enum StartResult {
        Matched,
        NotDecoded,
        NoMatch,
    }
    #[repr(u8)]
    enum Button {
        Power = 1,
        PowerOn = 2,
        PowerOff = 3,
    }
    #[repr(u8)]
    enum Group {
        TV = 1,
        Receiver = 3,
    }

    unsafe extern "C++" {
        include!("ir-picker/src/bridge.hpp");
        type QuestionKind;
        type StartResult;
        type Button;
        type Group;
        type Recording;
        fn load_recording(file: &str) -> Result<UniquePtr<Recording>>;
        fn button_name(key: u8) -> String;
        fn classify(name: &str) -> Button;
        fn nec(address: u32, command: u32) -> Vec<u32>;

        type Engine;
        fn create() -> UniquePtr<Engine>;
        fn size(self: &Recording) -> usize;
        fn name(self: &Recording, n: usize) -> String;
        fn timings(self: &Recording, n: usize) -> Vec<u32>;
        fn load(self: Pin<&mut Engine>, file: &str) -> Result<bool>;
        fn build(self: Pin<&mut Engine>, root: &str) -> Result<()>;
        fn save(self: &Engine, file: &str) -> Result<bool>;
        fn files(self: &Engine) -> usize;
        fn decoded(self: &Engine) -> usize;
        fn raw(self: &Engine) -> usize;
        fn missing(self: &Engine) -> usize;
        fn universal(self: &Engine) -> usize;
        fn add_string(self: Pin<&mut Engine>, name: &str) -> u32;
        fn add_remote(self: Pin<&mut Engine>, group: Group, brand: u32, model: u32, set: u32);
        fn add_key(self: Pin<&mut Engine>, id: u32, key: u8, address: u32, cmd: u32);
        fn finish(self: Pin<&mut Engine>);
        fn size(self: &Engine) -> u32;
        fn brand(self: &Engine, id: u32) -> u32;
        fn set(self: &Engine, id: u32) -> u32;
        fn group(self: &Engine, id: u32) -> Group;
        fn category(self: &Engine, id: u32) -> String;
        fn model(self: &Engine, id: u32) -> String;
        fn path(self: &Engine, id: u32) -> String;
        fn label(self: &Engine, id: u32) -> &CxxString;
        fn raw_only(self: &Engine, id: u32) -> bool;
        fn keys(self: &Engine, id: u32) -> Vec<u8>;
        fn start(self: Pin<&mut Engine>, data: &[u32]) -> StartResult;
        fn start_brand(self: Pin<&mut Engine>, id: u32);
        fn next(self: Pin<&mut Engine>) -> QuestionKind;
        fn button(self: &Engine) -> u8;
        fn options(self: &Engine) -> usize;
        fn option(self: &Engine, i: usize) -> String;
        fn value(self: &Engine, i: usize) -> u32;
        fn press(self: Pin<&mut Engine>, data: &[u32], note: &mut String) -> bool;
        fn missing_key(self: Pin<&mut Engine>);
        fn choose_brand(self: Pin<&mut Engine>, id: u32);
        fn choose_group(self: Pin<&mut Engine>, group: Group);
        fn other(self: Pin<&mut Engine>);
        fn skip(self: Pin<&mut Engine>);
        fn done(self: &Engine) -> bool;
        fn fuzzy(self: &Engine) -> bool;
        fn set_count(self: &Engine) -> usize;
        fn ranked(self: &Engine) -> Vec<u32>;
        fn candidates(self: &Engine) -> &CxxVector<u32>;
    }
}
