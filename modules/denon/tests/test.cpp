#include <denon/avr.h>
#include "sample.h"
#include <iostream>
#include <stdexcept>
#include <limits>

#define CHECK(condition)                                                                                     \
    do {                                                                                                     \
        if (!(condition))                                                                                    \
            throw std::runtime_error(#condition);                                                            \
    } while (false)

int main() {
    using namespace denon;
    try {
        auto inputs = parseInputs(sample::sources, sample::labels);
        CHECK(sample::correctInputs(inputs) && !inputs[0].hdmiPort);
        parseHdmiAssignments(inputs, sample::names, sample::assignments);
        CHECK(sample::correctInputs(inputs));
        CHECK(inputs[0].hdmiPort == 2 && inputs[1].hdmiPort == 4 && inputs[2].hdmiPort == 0);
        // Unknown codes and incomplete Web Control replies leave the main-zone list usable.
        std::string broken = sample::assignments;
        broken.replace(broken.find(">6</HDMI>"), 3, ">9<");
        parseHdmiAssignments(inputs, sample::names, broken);
        CHECK(!inputs[0].hdmiPort && inputs[1].hdmiPort == 4);
        broken = sample::assignments;
        broken.insert(broken.find("</List>"), R"(<Item index="6">3</Item>)");
        parseHdmiAssignments(inputs, sample::names, broken);
        CHECK(!inputs[0].hdmiPort && inputs[1].hdmiPort == 4);
        parseHdmiAssignments(inputs, "<SourceRename/>", sample::assignments);
        CHECK(sample::correctInputs(inputs) && !inputs[1].hdmiPort && !inputs[2].hdmiPort);
        CHECK(parseInputs(sample::model, sample::labels).empty());
        CHECK(parseInputs(sample::sources, "<rx>").empty());
        const auto disc = parseZone(sample::disc);
        CHECK(disc && sample::isDisc({*disc, parseSignal(sample::info)}));
        const auto player = parseZone(sample::player);
        CHECK(player && !sameSignalSource(*disc, *player));
        CHECK(parseModel(sample::model) == "AVR-X3900H");
        const auto standby = parseZone(sample::standby);
        CHECK(standby && !canReadSignal(*standby));
        CHECK(sameControlState(*disc, *disc));
        CHECK(!sameControlState(*standby, *standby));
        auto current = *disc;
        current.volumeDb = -47.0;
        CHECK(!sameControlState(*disc, current));
        current.volumeDb.reset();
        CHECK(!sameControlState(current, current));
        current = *disc;
        current.muted = true;
        CHECK(!sameControlState(*disc, current));
        current.muted.reset();
        CHECK(!sameControlState(current, current));
        current = *disc;
        current.input = "MPLAY";
        CHECK(!sameControlState(*disc, current));
        current = *disc;
        current.listeningMode = "Direct";
        CHECK(!sameControlState(*disc, current));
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
        const auto enter = parseMenuKey("select");
        CHECK(enter && std::get<MenuKey>(*enter) == MenuKey::enter);
        CHECK(commandPath(MenuKey::back) == "/goform/formiPhoneAppDirect.xml?MNRTN");
        CHECK(commandPath(MenuKey::openSetup) == "/goform/formiPhoneAppDirect.xml?MNMEN%20ON");
        CHECK(!commandPath(static_cast<MenuKey>(255)));
        CHECK(!parseMenuKey("setup") && !parseMenuKey("MNENT") && !parseMenuKey("up&PowerOn"));
        CHECK(!parseSetting("menu", "up") && !parseSetting("menu", "power"));
        CHECK(!needsSignal(MenuKey::info) && !matches({*disc, {}}, MenuKey::info));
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
        Reading soundtrack{{Power::on, "MPLAY", -42.5, true, "Dolby Atmos"}, settings};
        auto& signal = *soundtrack.signal;
        signal.codec = "DOLBY D+";
        CHECK(compressionBlock(soundtrack, Compression::medium)); // Loudness control unavailable.
        signal.loudness = true;
        CHECK(!compressionBlock(soundtrack, Compression::automatic));
        CHECK(matches(soundtrack, Compression::automatic) == true);
        CHECK(matches(soundtrack, Compression::medium) == false);
        signal.codec = "PCM";
        CHECK(!matches(soundtrack, Compression::medium).has_value());
        CHECK(!matches(soundtrack, Compression::automatic).has_value());
        CHECK(matches(soundtrack, DynamicVolume::light) == false);
        signal.codec = "DTS:X";
        signal.loudness.reset();
        CHECK(!compressionBlock(soundtrack, Compression::high));
        CHECK(compressionBlock(soundtrack, Compression::automatic));
        CHECK(!matches(soundtrack, Compression::automatic).has_value());
        CHECK(matches(soundtrack, Compression::high) == false);
        signal.compression.reset();
        CHECK(compressionBlock(soundtrack, Compression::off));
        CHECK(!parseZone("") && !parseZone("<html>oops</html>") && !parseZone(off + off));
        CHECK(!parseZone(off.substr(0, off.size() - 6)));
        CHECK(!parseZone("<rx><cmd><zone1>ON</zone1></cmd></rx>"));
        CHECK(!parseZone("<rx><cmd><zone2>ON</zone2></cmd><cmd/><cmd/><cmd/><cmd/></rx>"));
        CHECK(!parseZone("<rx><cmd><zone1>?</zone1></cmd><cmd/><cmd/><cmd/><cmd/></rx>"));
        CHECK(!parseZone("<rx><cmd><zone1>OFF</zone1><zone1>ON</zone1></cmd><cmd/><cmd/><cmd/><cmd/></rx>"));
        for (const std::string bad : {"nan", "0dB", "--", "-90.5", "99", "-1.7", "1e0", ""}) {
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
        const auto sig =
            parseSignal("<rx><cmd><name>GetVideoInfo</name><list><param name=\"hdmisigin\">2160p</param>"
                        "<param name=\"hdmisigout\">--- </param></list></cmd>"
                        "<cmd><name>GetAudioInfo</name><list><param name=\"signal\"> PCM   </param>"
                        "<param name=\"fs\" control=\"0\">48 kHz</param></list></cmd></rx>");
        CHECK(sig && sig->codec == "PCM" && sig->sampleRate.empty());
        CHECK(sig->hdmiIn == "2160p" && sig->hdmiOut.empty());
        CHECK(sig->channels.empty() && sig->hdrIn.empty() && sig->hdrOut.empty());
        const auto surround = parseSignal(R"(<rx>
            <cmd><name>GetInputSignal</name><list>
                <param name="inputsigb1" control="2">LFE</param>
                <param name="inputsigb2" control="2">FL</param>
                <param name="inputsigc2" control="2">C</param>
                <param name="inputsigd2" control="2">FR</param>
                <param name="inputsigb3" control="2">SL</param>
                <param name="inputsigd3" control="2">SR</param>
                <param name="inputsigb4" control="0">SBL</param>
                <param name="inputsigc4" control="1">SB</param>
            </list></cmd>
            <cmd><name>GetVideoInfo</name><list>
                <param name="hdmisigin">4K24:Dolby Vision</param>
                <param name="hdmisigout">1080p SDR</param>
            </list></cmd></rx>)");
        const std::vector<std::string> positions{"LFE", "FL", "C", "FR", "SL", "SR"};
        CHECK(surround && surround->channels == positions && surround->codec.empty());
        CHECK(surround->hdmiIn == "4K24" && surround->hdrIn == "Dolby Vision");
        CHECK(surround->hdmiOut == "1080p" && surround->hdrOut == "SDR");
        const auto unknown = parseSignal(R"(<rx>
            <cmd><name>GetActiveSpeaker</name><list><param name="activespb2" control="2">FL</param></list></cmd>
            <cmd><name>GetInputSignal</name><list><param name="inputsigb2" control="1">FL</param></list></cmd>
            <cmd><name>GetVideoInfo</name><list>
                <param name="hdmisigin">4K60</param><param name="hdmisigout" control="0">HDR10+</param>
            </list></cmd></rx>)");
        CHECK(unknown && unknown->channels.empty() && unknown->hdrIn.empty() && unknown->hdrOut.empty());
        CHECK(!parseSignal("<rx><cmd/></rx>"));
        std::cout << "Denon parser checks passed\n";
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
