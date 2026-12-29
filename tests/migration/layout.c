// Independent C11 client. Never bless a changed ABI solely from its generated assertions.
#include <puck_abi.h>

_Static_assert(sizeof(PkBatch) == 72 + 4 * sizeof(void*) && offsetof(PkBatch, kind) == 48, "ordered input");
_Static_assert(sizeof(PkReply) == 40 && offsetof(PkReply, value) == 32, "one effect");
_Static_assert(sizeof(PkTicket) == 24 && PK_EVENT_TOGGLE == 2, "operation identity");
_Static_assert(PK_STATUS_OK == 0 && PK_MODE_DEVICE == 1, "handshake");
_Static_assert(PK_EFFECT_REVOKE == 4 && PK_REASON_EXPIRED == 8, "retirement");

_Static_assert(sizeof(PkObservation) == 32 && offsetof(PkObservation, slot) == 24, "sensor provenance");
_Static_assert(sizeof(PkReceiver) == 32 + 10 * sizeof(void*), "Denon snapshot");
_Static_assert(sizeof(PkVerdict) == 8 + 4 * sizeof(void*), "Denon result");
_Static_assert(PK_PROP_AUDIO_MODE == 3 && PK_PROP_KEY == 10, "options");

uint32_t c_handshake(PkLimits* limits) {
    uint32_t (*query)(uint64_t, PkLimits*) = pk_query;
    return query(PK_FINGERPRINT, limits);
}
_Static_assert(sizeof(PkPoint) == 8 && offsetof(PkRegion, end) == 4, "paired coordinates and offsets");
_Static_assert(sizeof(PkGeometry) == 24 + 4 * sizeof(void*) && sizeof(PkArea) == 24, "bounded polygons");
_Static_assert(sizeof(PkOutline) == 16 + 2 * sizeof(void*) && PK_EVENT_HIT == 14, "projection");
_Static_assert(sizeof(PkOp) == 32, "Operation stride");
_Static_assert(sizeof(PkInfo) == 32, "Asset stride");
_Static_assert(sizeof(PkDisplay) == (sizeof(void*) == 4 ? 48 : 80), "Display descriptor");
