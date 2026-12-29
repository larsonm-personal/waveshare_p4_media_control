// This test provides the one reverse symbol itself. Force a faulty adapter
// to call back while another thread attempts input. Both must fail before
// Rust can borrow the same session a second time.
#include <puck_session.hpp>
#include <chrono>
#include <iostream>
#include <semaphore>
#include <thread>

namespace {
std::binary_semaphore entered{0}, resume{0};
puck::abi::Session* owner{};
uint32_t nested{}, verdict{};
} // namespace

extern "C" uint32_t pk_avr_eval(const PkReceiver*, const PkReceiver*, const PkOption*, uint32_t,
                                PkFacts* facts, PkVerdict*) {
    PkReply reply{};
    nested = owner->tryStep(PkBatch{}, reply);
    entered.release();
    if (!resume.try_acquire_for(std::chrono::seconds(5)))
        return PK_STATUS_INVALID;
    *facts = {};
    return PK_STATUS_OK;
}

int main() {
    puck::abi::Session session;
    owner = &session;
    std::thread worker([&] {
        PkEvaluation input{};
        PkFacts output{};
        verdict = session.exchange(PK_EVENT_RECEIVER, 0, input, output);
    });
    const bool blocked = entered.try_acquire_for(std::chrono::seconds(5));
    PkReply concurrent{};
    concurrent.value = 41;
    const auto status = session.tryStep(PkBatch{}, concurrent);
    PkDisplay display{};
    const auto frameStatus = session.frame(PkProjection{}, display);
    resume.release();
    worker.join();
    owner = nullptr;
    if (frameStatus != PK_STATUS_UNAVAILABLE || !blocked || verdict != PK_STATUS_OK ||
        status != PK_STATUS_UNAVAILABLE || nested != PK_STATUS_UNAVAILABLE || concurrent.value != 41 ||
        session.tryStep(PkBatch{}, concurrent) != PK_STATUS_OK)
        return 1;
    std::cout << "Recursive and concurrent entry refused before mutation\n";
}
