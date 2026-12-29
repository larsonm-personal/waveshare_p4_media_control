"""Private, in-process ABI. Fixed storage, no native handles or network representations."""

import controls
import documents
import handsets
import pages

# On a semantic change that needs a new host bump RULES even without layout changes.
RULES = 3
STATE_BYTES = 5696
STATE_ALIGN = 8
# Only these units can be used. C records have no implicit padding or bit fields.
UNITS = {
    "u32": ("tag", "bit", "capacity", "bytes", "mask", "attempt", "slot", "delay"),
    "i32": ("half_db", "detents", "operand", "tri", "pixel"),
    "usize": ("length",),
    "*const u8": ("borrow",),
    "*mut u8": ("writable",),
    "u64": ("ms", "id", "coordinate_bits"),
}
TAGS = {
    "status": {"ok": 0, "invalid": 1, "mismatch": 2, "capacity": 3, "closed": 4, "unavailable": 5},
    "mode": {"device": 1, "documents": 2, "demo": 3, "trial": 4},
    "event": {
        "tick": 0,
        "turn": 1,
        "toggle": 2,
        "sent": 3,
        "read": 4,
        "blocked": 5,
        "uncertain": 6,
        "reset": 7,
        "receiver": 8,
        "scene_start": 9,
        "scene_poll": 10,
        "scene_cancel": 11,
        "observations": 12,
        "regions": 13,
        "hit": 14,
        "outline": 15,
        "snapshot": 16,
        "direct": 17,
        "routes": 18,
        "lookup": 19,
        "press": 20,
        "touch": 21,
        "viewer": 22,
        "plan": 23,
        "menu": 24,
        "handset": 25,
        "review": 26,
        "service": 27,
        "monitor": 28,
        "document": 29,
        "shortcut": 30,
        "encoder": 31,
        "trial": 32,
        "home_key": 33,
    },
    "document": {
        name: index
        for index, name in enumerate(
            [
                "load",
                "render",
                "replace",
                "editor",
                "preview",
                "profile",
                "assets",
                "setup",
                "plan",
                "compare",
            ],
            1,
        )
    },
    "format": {"documents": 1},
    "section": {
        "value": 0,
        "wheel": 1,
        "display": 2,
        "pages": 3,
        "scenes": 4,
        "room": 5,
        "theme": 6,
        "options": 7,
        "shortcuts": 8,
        "switches": 9,
        "properties": 10,
        "limits": 11,
        "timers": 12,
        "setup": 13,
        "layout": 14,
        "geometry": 15,
        "content": 16,
        "actions": 17,
    },
    "setup": {"plain": 0, "back": 1, "install": 2},
    "setup_limit": {"rows": 128, "buttons": 4},
    "job": documents.JOBS,
    "document_change": documents.REVIEW,
    "bind": controls.KINDS,
    "site": controls.SITES,
    "key_change": {"hidden": 1, "overridden": 2},
    "plan_step": documents.STEPS,
    "plan_task": documents.TASK,
    "document_flag": {"comments": 1, "templates": 2, "publication": 4},
    "publication": {"reload": documents.RELOAD},
    "limit_document": {
        "file": 8192,
        "record": 16384,
        "fields": 8193,
        "count": len(documents.FILES),
        "plan": 131072,
    },
    "field": {
        name: index
        for index, name in enumerate(
            ["null", "false", "true", "integer", "unsigned", "real", "string", "array", "object"]
        )
    },
    "diagnostic": {
        name: index
        for index, name in enumerate(
            [
                "none",
                "encoding",
                "syntax",
                "duplicate",
                "depth",
                "number",
                "length",
                "stale",
                "shape",
                "version",
                "unknown",
            ]
        )
    },
    "monitor": {
        "watch": 1,
        "update": 2,
        "stop": 3,
        "start": 4,
        "receiver": 5,
        "comparison": 6,
        "tick": 7,
        "finish": 8,
        "discard": 9,
    },
    "capture": {"idle": 0, "waiting": 1, "recording": 2, "finished": 3},
    "monitor_limit": {"changes": 256},
    "service": {"check": 1, "off": 2, "on": 3, "activate": 4},
    "binding": {"absent": 0, "switch": 1, "light": 2, "scene": 3},
    "origin": {"direct": 0, "scene": 1, "guarded": 2},
    "gate": {"refuse": 0, "read": 1, "write": 2, "unchanged": 3},
    "review": {"open": 1, "close": 2, "begin": 3, "finish": 4, "cancel": 5},
    "scope": {"read": 0, "local": 1, "browser": 2},
    "family": {name.lower(): i for i, name in enumerate(handsets.ROLES, 1)},
    "assignment": {name.lower(): i for i, name in enumerate(handsets.ACTIONS, 1)},
    "player": {"off": 0, "disc": 1, "shield": 2, "roku": 3, "phone": 4},
    "routeflag": {"changing": 1, "tv_off": 2, "app": 4, "expired": 8, "awake": 16, "foreground": 32},
    "lookup": {"binding": 1, "handset": 2, "player": 3},
    "target": {"hidden": 0, "home": 1, "favorite": 2, "scene": 3},
    "link": {"ip_only": 0, "ip_first": 1, "ir_only": 2},
    "offer": {
        "busy": 1,
        "disabled": 2,
        "explicit_ir": 4,
        "api": 8,
        "permits_ir": 16,
        "assigned": 32,
        "waiting_for_app": 64,
    },
    "via": {
        "api": 0,
        "infrared": 1,
        "disabled": 2,
        "no_api": 3,
        "requires_api": 4,
        "missing": 5,
        "no_app": 6,
        "busy": 7,
    },
    "shape": {"disc": 0, "button": 1, "rectangle": 2, "row": 3, "sector": 4},
    "edge": {"probe": 0, "down": 1, "move": 2, "up": 3, "lost": 4, "browser": 5, "turn": 6},
    "touchflag": {"local": 1, "immediate": 2},
    "touchmode": {"list": 1, "smooth": 2, "inert": 4},
    "viewer": {"open": 0, "close": 1, "down": 2, "move": 3, "up": 4, "lost": 5, "turn": 6, "restore": 7},
    "vflag": {"changed": 1, "back": 2, "held": 4, "dismiss": 8},
    "page": {key.lower(): i for i, key in enumerate(pages.PAGES, 1)},
    "trial": {
        name: i
        for i, name in enumerate(
            ["start", "arm", "cancel", "turn", "tick", "dispatch", "observe", "skipped", "failure"]
        )
    },
    "trial_phase": {
        name: i
        for i, name in enumerate(["new", "watching", "armed", "queued", "checking", "confirmed", "stopped"])
    },
    "trial_outcome": {
        name: i
        for i, name in enumerate(
            [
                "none",
                "invalid",
                "armed",
                "dispatch",
                "timeout",
                "confirmed",
                "read_again",
                "unconfirmed",
                "changed_source",
                "failed",
                "skipped",
            ]
        )
    },
    "trial_flag": {"known": 1, "audible": 2, "same": 4},
    "encoder": {"select": 0, "clear": 1, "turn": 2, "wake": 3, "toggle": 4, "poll": 5},
    "encoder_flag": {
        "known": 1,
        "muted": 2,
        "target_mute": 4,
        "wake": 8,
        "pending": 16,
        "waiting": 32,
        "accepted": 64,
    },
    "encoder_time": {"timeout": 1200, "stale": 3000},
    "shortcut": {
        name: index
        for index, name in enumerate(
            ["open", "close", "back", "select", "capture", "control", "guide", "tick", "saved", "find"]
        )
    },
    "editing": {
        name: index
        for index, name in enumerate(
            [
                "closed",
                "list",
                "edit",
                "trigger",
                "listen",
                "modifier",
                "group",
                "key",
                "device",
                "action",
                "conflict",
                "review",
                "remove",
                "guide",
            ]
        )
    },
    "key_flag": {"navigation": 1, "playback": 2, "volume": 4},
    "editor_flag": {"awake": 1, "guide": 2, "choices": 4, "listen": 8},
    "editor_result": {"same": 0, "paint": 1, "expired": 2, "save": 3, "failed": 4},
    "menu": {"reset": 0, "press": 1, "open": 2, "scroll": 3},
    "tab": {
        "home": 0,
        "favorites": 1,
        "scenes": 2,
        "settings": 3,
        "network": 4,
        "browser": 5,
        "step": 6,
        "playback": 7,
        "remote": 8,
        "keypad": 9,
        "switches": 10,
        "choices": 11,
        "shortcuts": 12,
        "pairing": 13,
    },
    "pref": {"navigation": 1, "network": 2, "elapsed": 4, "volume": 8, "audio": 16, "video": 32},
    "reset": {"hidden": 0, "ready": 1, "confirm": 2, "failed": 3},
    "save": {"hidden": 0, "ready": 1, "saved": 2, "failed": 3},
    "lane": {"player": 0, "handset": 1, "remote": 2},
    "press": {"request": 0, "dispatch": 1, "sent": 2, "blocked": 3, "uncertain": 4, "cancel": 5},
    "permit": {"ignored": 0, "reserved": 1, "allowed": 2, "sent": 3, "uncertain": 4, "blocked": 5, "busy": 6},
    "goal": {"none": 0, "compression": 1, "outlet": 2},
    "button": {
        "select": 0,
        "observe": 1,
        "retry": 2,
        "checked": 3,
        "sent": 4,
        "uncertain": 5,
        "refused": 6,
        "cancel": 7,
        "light": 8,
        "accepted": 9,
        "denied": 10,
        "lost": 11,
        "reset": 12,
        "light_tick": 13,
    },
    "sample": {"missing": 0, "changed": 1, "blocked": 2, "different": 3, "matches": 4},
    "dispatch": {"none": 0, "check": 1, "write": 2, "activate": 3},
    "outcome": {
        "none": 0,
        "already": 1,
        "confirmed": 2,
        "changed": 3,
        "blocked": 4,
        "unavailable": 5,
        "refused": 6,
        "timeout": 7,
        "cancelled": 8,
        "accepted": 9,
        "denied": 10,
        "lost": 11,
        "ignored": 12,
    },
    "op": {"box": 1, "arc": 2, "text": 3, "image": 4, "thumb": 5, "list": 6},
    "surface": {"panel": 1, "web": 2},
    "device": {"none": 0, "receiver": 1, "tv": 2, "input": 3, "outlet": 4, "audio": 5, "tv_input": 6},
    "power": {"unknown": 0, "off": 1, "on": 2},
    "phase": {
        "ready": 0,
        "send": 1,
        "confirming": 2,
        "missing": 3,
        "settling": 4,
        "lead": 5,
        "finishing": 6,
        "skipped": 7,
        "failed": 8,
    },
    "branch": {"none": 0, "then": 1, "else": 2, "skip": 3, "fail": 4},
    "action": {"optional": 1, "input": 2},
    "prop": {
        "power": 1,
        "input": 2,
        "audio_mode": 3,
        "compression": 4,
        "dynamic_volume": 5,
        "volume": 6,
        "mute": 7,
        "loudness": 8,
        "dynamic_eq": 9,
        "key": 10,
    },
    "effect": {"none": 0, "set_volume": 1, "set_mute": 2, "read": 3, "revoke": 4},
    "flag": {"level": 1, "mute": 2, "ceiling": 4},
    "reason": {
        "none": 0,
        "confirmed": 1,
        "limit_missing": 2,
        "unavailable": 3,
        "limit": 4,
        "blocked": 5,
        "uncertain": 6,
        "source": 7,
        "expired": 8,
        "unchanged": 9,
        "external": 10,
        "busy": 11,
    },
}

# PkOp uses integer words for every tag. No union access or packed structs.
# The high half of kind holds the one-based list row until projection.
# The operands after x,y are in declaration order. The generator uses these
# names for C++ factories and emits the same order for replay dispatch.
PAINT = {
    "fonts": [14, 16, 18, 20, 22, 24, 28, 32, 36, 48],
    "limits": {"ops": 1024, "text": 65536, "points": 64, "info": 1, "rows": 256},
    "fields": {
        "box": "width height fill edge radius",
        "arc": "radius thickness color start end",
        "text": "width offset color length_font anchor_spacing_after",
        "image": "width height color slot info",
        "thumb": "width height fill travel radius",
        "list": "width height children position limit",
    },
}

GEOMETRY = {
    "keys": "buttons",
    "polygon": "polygon",
    "image": "image",
    "width": "width",
    "height": "height",
    "x": "x",
    "y": "y",
    "vertices": 64,
    "count": 128,
}
# Layout, producer and units. One item per step. All timestamps are milliseconds
# on the same monotonic clock. Zero operation means no work, zero source means absent.
RECORDS = {
    # All spans are exact byte counts, borrowed for one call. The generated facade checks
    # alignment, size, length limits and mutability before exposing slices.
    "PkBytes": ("native", "data:borrow bytes:length"),
    "PkBuffer": ("native", "data:writable bytes:length"),
    "PkDocument": (
        "native",
        "base:id expected:id text:PkBytes facts:PkBytes index:PkBuffer decoded:PkBuffer output:PkBuffer "
        "version:tag operation:tag section:tag flags:mask",
    ),
    "PkDocumentReport": (
        "rust",
        "base:id diagnostic:tag offset:slot records:capacity bytes:bytes changes:mask jobs:capacity",
    ),
    "PkAssetSpan": ("rust", "offset:bytes length:bytes"),
    "PkJob": ("rust", "frame:id slot:slot kind:tag source:slot ordinal:slot"),
    "PkBinding": ("rust", "kind:tag operand:slot"),
    "PkSceneGoal": ("rust", "receiver:tag tv:tag player:tag options:mask initial:bit"),
    "PkAssetPlan": ("rust", "generation:id roles:mask bytes:bytes"),
    "PkTagged": ("native", "id:PkBytes tags:mask slot:slot"),
    "PkCatalog": (
        "native",
        "role:PkBytes family:PkBytes id:PkBytes keys:PkBytes revision:tag count:capacity",
    ),
    "PkTrigger": ("rust", "usage:tag ctrl:bit shift:bit"),
    "PkPlanStep": ("rust", "kind:tag slot:slot group:slot wait_ms:delay flags:mask"),
    "PkField": ("rust", "kind:tag first:slot second:slot after:slot"),
    "PkOp": ("native", "kind:tag x:pixel y:pixel w:pixel h:pixel paint:mask a:mask b:mask"),
    "PkInfo": (
        "native",
        "revision:slot first:slot count:capacity min_x:pixel max_x:pixel min_y:pixel max_y:pixel step:pixel",
    ),
    "PkSource": ("native", "ops:PkBytes text:PkBytes points:PkBytes info:PkBytes"),
    "PkProjection": ("native", "serial:id data:PkSource surface:tag revision:slot"),
    "PkStamp": ("rust", "serial:id revision:slot shared:bit"),
    "PkCounts": ("rust", "ops:capacity text:bytes points:capacity info:capacity"),
    "PkDisplay": ("native", "ops:PkBuffer text:PkBuffer points:PkBuffer info:PkBuffer required:PkCounts"),
    "PkPoint": ("native", "x:pixel y:pixel"),
    "PkRegion": ("native", "id:slot end:capacity"),
    "PkAssignment": ("native", "id:PkBytes label:PkBytes value:PkBytes action:tag slot:slot"),
    "PkHandset": (
        "native",
        "bindings:PkBytes role:PkBytes id:PkBytes expected:PkBytes device:tag "
        "revision:slot wanted:slot count:capacity",
    ),
    "PkGeometry": (
        "native",
        "points:PkBytes regions:PkBytes width:pixel height:pixel x:coordinate_bits y:coordinate_bits",
    ),
    "PkArea": ("rust", "left:pixel top:pixel right:pixel bottom:pixel smallest:pixel hit:slot"),
    "PkOutline": ("native", "points:PkBytes origin:PkPoint width:pixel pixels:pixel"),
    "PkReceiver": (
        "native",
        "input:PkBytes mode:PkBytes codec:PkBytes compression:PkBytes "
        "dynamic_volume:PkBytes power:bit has_db:bit half_db:half_db muted:tri signal:bit "
        "loudness:tri dynamic_eq:tri present:bit",
    ),
    "PkOption": ("native", "token:PkBytes property:tag value:operand"),
    "PkVerdict": ("rust", "canonical:PkBytes blocked:PkBytes known:bit matched:tri"),
    "PkFacts": ("rust", "blocked:PkBytes readable:bit same_source:bit same_control:bit count:capacity"),
    "PkEvaluation": ("native", "current:PkReceiver previous:PkReceiver choices:PkBytes"),
    "PkSwitch": ("native", "slot:slot power:tag required:bit settle:delay group:slot"),
    "PkSeen": ("native", "started:ms stable:ms present:bit power:tag"),
    "PkAction": ("native", "device:tag power:tag slot:slot flags:mask group:slot setting:tag"),
    "PkSound": ("native", "property:tag branch:tag setting:tag matched:tri"),
    "PkPlan": (
        "native",
        "lead:ms timeout:ms before:PkBytes after:PkBytes guard:PkBytes "
        "input:PkBytes port:PkBytes receiver:tag tv:tag linked:bit attempts:attempt "
        "settings:capacity skip:bit",
    ),
    "PkScene": (
        "native",
        "run:id plan:PkPlan power:PkSeen television:PkSeen input_time:PkSeen "
        "tv_time:PkSeen codec_time:PkSeen waiting:PkAction signal_codec:PkBytes outlets:PkBytes "
        "input:PkBytes port:PkBytes actual:PkBytes expected:PkBytes choices:PkBytes "
        "source_current:bit selected:tag",
    ),
    "PkComparison": (
        "rust",
        "guard:bit input_current:bit input_matches:bit port_matches:bit audio_current:bit branch:tag",
    ),
    "PkDecision": (
        "rust",
        "run:id remaining:ms action:PkAction phase:tag attempt:attempt branch:tag active:bit",
    ),
    "PkRouteEntry": ("native", "input:slot port:slot player:tag"),
    "PkRoutes": ("native", "rows:PkBytes input:slot port:slot selected:slot flags:mask disc:mask roku:mask"),
    "PkNavigation": ("rust", "active:tag observed:slot check_tv:bit mismatch:bit commands:mask cast:bit"),
    "PkHomeKey": ("native", "key:slot assigned:mask ir:mask scenes:mask blocked:mask player:mask flags:mask"),
    "PkLookup": ("native", "subject:tag mode:tag flags:mask slot:slot mask:mask overrides:mask"),
    "PkEpoch": ("native", "config:slot owner:slot receiver:slot tv:slot shield:slot assistant:slot"),
    # Controls are front-to-back, in signed pixels from the face center.
    # Disc/button = center x,y, radius,0; rectangle = center and dimensions;
    # row = [left,right) x [top,bottom); sector = inner,outer,start,end.
    "PkHotspot": ("native", "shape:tag key:slot flags:mask a:pixel b:pixel c:pixel d:pixel"),
    "PkTouch": (
        "native",
        "page:id bindings:id areas:PkBytes kind:tag flags:mask height:pixel "
        "x:pixel y:pixel end_x:pixel end_y:pixel steps:detents",
    ),
    "PkMotion": ("rust", "accepted:bit key:slot pixels:pixel rows:operand steps:detents pressed:slot"),
    "PkRect": ("native", "x:pixel y:pixel width:pixel height:pixel"),
    "PkSetupControl": (
        "native",
        "key:PkBytes label:PkBytes bounds:PkRect top:pixel bottom:pixel page:slot guard:tag",
    ),
    # The fitted public map is borrowed on down/up. No SVG, credentials or
    # native image handle is needed to clamp a movement or highlight a region.
    "PkLens": (
        "native",
        "area:PkArea width:pixel height:pixel target:pixel header:pixel track:pixel "
        "back:PkRect zoom:PkRect notice:PkRect",
    ),
    "PkViewer": (
        "native",
        "scale:coordinate_bits cx:coordinate_bits cy:coordinate_bits spec:PkBytes points:PkBytes "
        "regions:PkBytes config:slot asset:slot role:slot kind:tag notice:bit x:pixel y:pixel steps:detents",
    ),
    "PkView": (
        "rust",
        "scale:coordinate_bits cx:coordinate_bits cy:coordinate_bits x:coordinate_bits y:coordinate_bits "
        "left:pixel top:pixel width:pixel height:pixel min_x:pixel max_x:pixel min_y:pixel max_y:pixel "
        "step:pixel highlight:slot button:slot flags:mask",
    ),
    "PkMenuRow": ("native", "title:PkBytes note:PkBytes opens:bit local:bit"),
    "PkPage": (
        "native",
        "numbers:PkBytes labels:PkBytes rows:PkBytes ops:PkBuffer text:PkBuffer targets:PkBuffer "
        "kind:tag controls_only:bit",
    ),
    "PkPlanned": ("rust", "ops:capacity text:bytes targets:capacity flags:mask height:pixel"),
    "PkSelection": (
        "native",
        "dark:ms sleep:ms view:tag position:pixel flags:mask restore:tag save:tag rows:capacity",
    ),
    "PkTrial": ("native", "sampled:ms kind:tag flags:mask level:half_db steps:detents"),
    "PkTrialReport": (
        "rust",
        "deadline:ms next_read:ms valid_until:ms requested:ms phase:tag target:half_db outcome:tag "
        "retries:attempt at_start:bit replace:bit expired:bit can_arm:bit",
    ),
    "PkEncoder": (
        "native",
        "kind:tag flags:mask floor:half_db ceiling:half_db steps:detents level:half_db",
    ),
    "PkAdjustment": (
        "rust",
        "flags:mask seen:half_db target:half_db delta:half_db change:tag value:operand",
    ),
    "PkShortcutInput": (
        "native",
        "codes:PkBytes kind:tag flags:mask rows:capacity value:slot",
    ),
    "PkShortcutPage": (
        "rust",
        "deadline:ms stage:tag change:tag group:slot selected:slot source:slot duplicate:slot "
        "chord:slot consumed:bit put:slot erase:slot",
    ),
    "PkMenu": (
        "native",
        "state:PkSelection screen:PkBytes sleep:PkBytes kind:tag key:slot destination:tag delta:pixel",
    ),
    "PkEdited": ("rust", "state:PkSelection consumed:bit reset:bit"),
    "PkMonitor": ("native", "route:PkEpoch sampled:ms event:tag value:tag"),
    "PkMonitoring": (
        "rust",
        "origin:ms until:ms expires:ms samples:slot changes:slot phase:tag watching:bit",
    ),
    "PkPress": ("native", "operation:id pins:PkEpoch lane:tag event:tag"),
    "PkPermit": ("rust", "operation:id deadline:ms result:tag lane:tag"),
    "PkDirect": (
        "native",
        "operation:id source:id started:ms timeout:ms event:tag goal:tag target:slot on:bit "
        "sample:tag limit:attempt available:bit reserved:bit",
    ),
    "PkDirectReport": (
        "rust",
        "operation:id light:id wait:ms notice:ms lights_notice:ms attempt:attempt replaced:bit "
        "selected:bit scheduled:bit effect:tag outcome:tag",
    ),
    "PkLimits": ("rust", "bytes:bytes alignment:bytes effects:capacity cancellations:capacity"),
    "PkObservation": ("native", "source:id started_ms:ms received_ms:ms slot:slot power:tag"),
    "PkService": (
        "native",
        "seen:PkObservation source:id operation:id issued:ms expires:ms "
        "slot:slot service:tag binding:tag origin:tag",
    ),
    "PkFeed": ("native", "source:id items:PkBytes"),
    "PkReview": ("native", "owner:id configuration:id operation:id action:tag scope:tag"),
    "PkTicket": ("rust", "operation:id deadline_ms:ms source:id"),
    "PkBatch": (
        "native",
        "now_ms:ms started_ms:ms received_ms:ms source:id operation:id receipt_ms:ms "
        "kind:tag flags:mask level:half_db ceiling:half_db steps:detents capacity:capacity "
        "payload:PkBytes output:PkBuffer",
    ),
    "PkReply": ("rust", "ticket:PkTicket effect:tag reason:tag value:operand attempt:attempt"),
}
# The caller owns storage, keeps it pinned and zeroes it before first init.
# Inputs and outputs are disjoint and borrowed only until the function returns.
EXPORTS = {
    "query": ("fingerprint:u64 out:*PkLimits", "Check the build before allocating or initializing."),
    "init": ("state:*u8 bytes:u32 mode:u32", "Init once in DEVICE or isolated DOCUMENTS mode."),
    "step": ("state:*u8 batch:&PkBatch reply:*PkReply", "On error do not consume input or write any output."),
    "frame": (
        "state:&u8 request:&PkProjection out:*PkDisplay",
        "Read one revision. Capacity writes only required counts. All spans are disjoint.",
    ),
    "drop": ("state:*u8", "Stop producers, invalidate pending work, then release exactly once."),
}
IMPORTS = {
    "avr_eval": (
        "current:&PkReceiver previous:&PkReceiver choices:&PkOption count:u32 "
        "facts:*PkFacts results:*PkVerdict",
        "Pure rule query. Borrow all inputs for this call only. Return immutable library literals.",
    ),
}
# Small native allowlist. Each entry selects a checked template, never arbitrary code.
DENON = {
    "header": "denon/avr.h",
    "api": 1,
    "thread": "owner",
    "cleanup": "borrow",
    "null": "unavailable",
    "error": "blocked",
    "observation": [("volumeDb", "optional_db"), ("muted", "optional_bool")],
    "commands": [("set_volume", "SetVolume", "half_db"), ("set_mute", "SetMute", "bit")],
    "range": [-160, 36],
    "properties": [
        ("power", "Power", "power"),
        ("input", "Input", "token:input"),
        ("audio_mode", "SoundMode", "token:mode"),
        ("compression", "Compression", "token:compression"),
        ("dynamic_volume", "DynamicVolume", "token:dynamic-volume"),
        ("volume", "SetVolume", "half_db"),
        ("mute", "SetMute", "bool:muted"),
        ("loudness", "SetLoudness", "bool:enabled"),
        ("dynamic_eq", "SetDynamicEq", "bool:enabled"),
        ("key", "MenuKey", "menu"),
    ],
    "limit": 64,
    "token_bytes": 256,
    "hooks": {
        "sameSignalSource": "VolumeControl compares the displayed zone. Test level_replay/source.",
        "sendIfUnchanged": "Receiver owns permission, cancellation and preflight. Test check_receiver.",
    },
}
