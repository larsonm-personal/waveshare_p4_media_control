#include <denon/avr.h>
#include <iostream>
#include <stdexcept>
#include <limits>

#define CHECK(condition) do { if (!(condition)) throw std::runtime_error(#condition); } while(false)

int main() {
    using namespace denon;
    try {
        // Based on a five-command X3900H reply. The other zone and the
        // receiver's absolute display scale must never supply main-zone dB.
        const std::string off =
            "<rx><cmd><zone1>OFF</zone1><zone2>ON</zone2></cmd>"
            "<cmd><zone1><source>NET</source></zone1><zone2><source>BD</source></zone2></cmd>"
            "<cmd><zone1><volume>-35.0</volume><dispvalue>45.0</dispvalue></zone1>"
            "<zone2><volume>-40</volume></zone2></cmd>"
            "<cmd><zone1>off</zone1><zone2>on</zone2></cmd>"
            "<cmd><surround>Stereo     </surround></cmd></rx>";
        const auto zone = parseZone(off);
        CHECK(zone && zone->power == Power::standby && zone->input == "NET");
        CHECK(zone->volumeDb == -35.0 && zone->muted == false && zone->listeningMode == "Stereo");
        const auto active = parseZone(
            "<rx><cmd><zone1>ON</zone1></cmd><cmd><zone1><source> SAT&amp;CBL </source></zone1></cmd>"
            "<cmd><zone1><volume>-32.5</volume></zone1></cmd><cmd><zone1>on</zone1></cmd><cmd/></rx>");
        CHECK(active && active->power == Power::on && active->input == "SAT&CBL");
        CHECK(active->volumeDb == -32.5 && active->muted == true && active->listeningMode.empty());
        auto changed = *active;
        changed.listeningMode = "Stereo";
        CHECK(!sameSignalSource(*active, changed));
        changed.power = Power::standby;
        CHECK(!canReadSignal(changed));
        CHECK(!needsSignal(SetVolume{-40.0}) && !needsSignal(SetMute{true}) && !needsSignal(Power::on));
        CHECK(!needsSignal(Input::bluRay) && !needsSignal(SoundMode::direct));
        CHECK(needsSignal(Compression::low) && needsSignal(DynamicVolume::heavy));
        CHECK(needsSignal(SetDynamicEq{true}) && needsSignal(SetLoudness{false}));
        CHECK(commandPath(Power::on) == "/goform/formiPhoneAppPower.xml?1+PowerOn");
        CHECK(commandPath(Power::standby) == "/goform/formiPhoneAppPower.xml?1+PowerStandby");
        CHECK(commandPath(SetVolume{-31.5}) == "/goform/formiPhoneAppVolume.xml?1+-31.5");
        CHECK(commandPath(SetVolume{-0.5}) == "/goform/formiPhoneAppVolume.xml?1+-0.5");
        CHECK(!commandPath(SetVolume{-80.5}) && !commandPath(SetVolume{-40.1}));
        CHECK(!commandPath(SetVolume{std::numeric_limits<double>::quiet_NaN()}));
        CHECK(commandPath(SetMute{true}) == "/goform/formiPhoneAppMute.xml?1+MuteOn");
        CHECK(commandPath(SetMute{false}) == "/goform/formiPhoneAppMute.xml?1+MuteOff");
        CHECK(inputFromName("Media Player") == Input::mediaPlayer);
        CHECK(inputFromName("MPLAY") == Input::mediaPlayer);
        CHECK(inputFromName("CBL/SAT") == Input::cableSat);
        CHECK(!inputFromName("BD&X=1"));
        CHECK(commandPath(Input::bluRay) == "/goform/formiPhoneAppDirect.xml?SIBD");
        CHECK(commandPath(Input::bluetooth) == "/goform/formiPhoneAppDirect.xml?SIBT");
        CHECK(commandPath(Input::cableSat) == "/goform/formiPhoneAppDirect.xml?SISAT/CBL");
        CHECK(commandPath(SoundMode::pureDirect) == "/goform/formiPhoneAppDirect.xml?MSPURE%20DIRECT");
        CHECK(commandPath(Compression::high) == "/goform/formiPhoneAppDirect.xml?PSDRC%20HI");
        CHECK(commandPath(DynamicVolume::light) == "/goform/formiPhoneAppDirect.xml?PSDYNVOL%20LIT");
        const auto settings = parseSignal(
            "<rx><cmd><name>GetSurroundParameter</name><list><param name=\"dyncomp\" control=\"1\">4</param>"
            "<param name=\"loudness\" control=\"0\">0</param></list></cmd>"
            "<cmd><name>GetAudyssey</name><list><param name=\"dynamicvol\">0</param>"
            "<param name=\"dynamiceq\">1</param></list></cmd></rx>");
        CHECK(settings && settings->compression == Compression::automatic && !settings->loudness);
        CHECK(settings->dynamicVolume == DynamicVolume::off && settings->dynamicEq == true);
        CHECK(!parseZone("") && !parseZone("<html>oops</html>") && !parseZone(off + off));
        CHECK(!parseZone(off.substr(0, off.size()-6)));
        CHECK(!parseZone("<rx><cmd><zone1>ON</zone1></cmd></rx>"));
        CHECK(!parseZone("<rx><cmd><zone2>ON</zone2></cmd><cmd/><cmd/><cmd/><cmd/></rx>"));
        CHECK(!parseZone("<rx><cmd><zone1>?</zone1></cmd><cmd/><cmd/><cmd/><cmd/></rx>"));
        CHECK(!parseZone("<rx><cmd><zone1>OFF</zone1><zone1>ON</zone1></cmd><cmd/><cmd/><cmd/><cmd/></rx>"));
        for (const std::string bad : {"nan","0dB","--","-90.5","99","-1.7","1e0",""}) {
            auto example = off;
            example.replace(example.find("-35.0"), 5, bad);
            const auto parsed = parseZone(example);
            CHECK(parsed && !parsed->volumeDb);
        }
        auto bare = parseZone("<rx><cmd><zone1>ON</zone1></cmd><cmd/><cmd/><cmd/><cmd/></rx>");
        CHECK(bare && !bare->volumeDb && !bare->muted && bare->input.empty());
        CHECK(!canReadSignal(*bare));
        CHECK(parseModel("<Device_Info><ModelName> AVR-X3900H </ModelName></Device_Info>") == "AVR-X3900H");
        CHECK(!parseModel("<html><ModelName>AVR-X3900H</ModelName></html>"));
        const auto sig = parseSignal(
            "<rx><cmd><name>GetVideoInfo</name><list><param name=\"hdmisigin\">2160p</param>"
            "<param name=\"hdmisigout\">--- </param></list></cmd>"
            "<cmd><name>GetAudioInfo</name><list><param name=\"signal\"> PCM   </param>"
            "<param name=\"fs\" control=\"0\">48 kHz</param></list></cmd></rx>");
        CHECK(sig && sig->codec == "PCM" && sig->sampleRate.empty());
        CHECK(sig->hdmiIn == "2160p" && sig->hdmiOut.empty());
        CHECK(!parseSignal("<rx><cmd/></rx>"));
        std::cout << "Denon parser checks passed\n";
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
