/* exported keyboardUsage */

// Browser physical key codes in USB Keyboard/Keypad order, starting at 0x04.
// Tab is reserved for leaving the control. Browsers fold Non-US # into Backslash.
const keyboardUsage = (() => {
    const codes = [
        ..."ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("").map((key) => "Key" + key),
        ..."1234567890".split("").map((key) => "Digit" + key),
        ...(
            "Enter Escape Backspace - Space Minus Equal BracketLeft BracketRight Backslash - " +
            "Semicolon Quote Backquote Comma Period Slash CapsLock " +
            "F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 PrintScreen ScrollLock Pause " +
            "Insert Home PageUp Delete End PageDown ArrowRight ArrowLeft ArrowDown ArrowUp " +
            "NumLock NumpadDivide NumpadMultiply NumpadSubtract NumpadAdd NumpadEnter"
        ).split(" "),
        ..."1234567890".split("").map((key) => "Numpad" + key),
        "NumpadDecimal",
        "IntlBackslash",
        "ContextMenu",
    ];
    return (code) => {
        const index = codes.indexOf(code);
        return index < 0 || code === "-" ? undefined : index + 4;
    };
})();
