// The panel and the test share the sequence. These are instructions for
// the person at the monitor. They never grant access to the guest.
export const evening = [
    [
        "factory",
        "Sign in to a fresh puck",
        "Start with a new room. On Network info, tap the password line. Open Webmin in a tab and compare its certificate with the dial. Return here, choose Load phone and sign in with the dial password.",
        "Check that the puck has no saved receiver.",
    ],
    [
        "discover",
        "Find the receiver",
        "In Webmin choose Room tools > Pair equipment. Confirm your password and Scan for devices. Select Denon and verify the AVR-X3900H.",
        "Look for four devices and a receiver at -45 dB. Unlock setup again if it expires.",
    ],
    [
        "tv",
        "Approve the TV",
        "Select the LG TV in Webmin. Choose Allow on the prompt in Equipment.",
        "The TV should report HDMI 1. Keep the default wiring.",
    ],
    [
        "shield",
        "Connect the Shield",
        "Request a Shield code in Webmin. Enter the six characters shown here before they expire.",
        "Wait for the Shield app reading. Request a fresh code if needed.",
    ],
    [
        "plugs",
        "Assign two outlets",
        "Under Pairing and recent requests, show the Home Assistant token. Use it only with the simulated HTTP service at 192.0.2.12. Allow HTTP here, check the links and save Plug A as Rack A and Plug B as Sofa B.",
        "Check both assignments. Leave Rack B and Sofa A unassigned.",
    ],
    [
        "limit",
        "Set a rehearsal limit",
        "Under Denon receiver > Volume limit, enter -30 dB and confirm. This is a simulated example only.",
        "Verify the limit is saved. The receiver should still read -45 dB.",
    ],
    [
        "watch",
        "Watch the Shield",
        "On the dial or in Room controls, open Scenes and tap Shield. Check the route. PCM may skip compression. Choose Watch Cast in Webmin. Use Play and Pause on the Cast remote below.",
        "Check both plugs are on, video goes through Denon to HDMI 1 and playback follows the remote. If observation stops, verify the route and choose Watch Cast again. Stop watching after Pause.",
    ],
    [
        "standby",
        "Check Shield on the same input",
        "Select Shield again while it is awake. Press Power on the Shield remote below, wait for sleep and select Shield again. Use Stay offline for Shield and select the scene again. Restore replies, wait for sleep and wake it with its own remote.",
        "Denon stays on Media Player. Look for Wake Shield during sleep and Check Shield without a report. Compare Home with the last result in Webmin after waking.",
    ],
    [
        "override",
        "Change the input by hand",
        "Press Disc on the Denon remote below, without running a new scene.",
        "Check the signal path changes to Disc. Wait for the puck to report BD.",
    ],
    [
        "app",
        "Lose the TV connection",
        "In Interruptions and time choose LG TV > Stay offline and Apply. Press Home on the LG remote and TV audio on Denon. Apply Restore replies to LG TV.",
        "Wait for a fresh TV app reading. Video stays on the TV and audio returns over eARC.",
    ],
    [
        "phone",
        "Listen to the phone",
        "Use Power on the LG remote. Wait for the puck to see TV standby, then open Scenes and tap Phone.",
        "Check the receiver switches to BT with the TV off. The audio path starts at Phone.",
    ],
    [
        "restart",
        "Restart the puck",
        "Choose Restart puck. After boot, sign in again and unlock Pair equipment to check the volume limit.",
        "Verify -30 dB and both outlet links survived. No new TV approval or Shield code should be needed.",
    ],
    [
        "block",
        "Block a shutdown",
        "In Interruptions and time choose Home Assistant > Stick Rack A and Apply. Tap All off in the middle of Scenes.",
        "Wait for the blocked result. Rack A and the receiver must stay on.",
    ],
    [
        "recover",
        "Finish the evening",
        "Apply Free outlet to Home Assistant. Return to Scenes and tap All off again.",
        "Check both assigned outlets turn off before receiver standby. Look for confirmation on the puck, then choose Quit media puck.",
    ],
];
