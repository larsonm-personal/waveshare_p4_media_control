#pragma once
#include <denon/avr.h>
// Synthetic replies for both the host parser and the ESP-IDF loopback test.
namespace sample {
constexpr char model[] = "<Device_Info><ModelName>AVR-X3900H</ModelName></Device_Info>";
// Main zone second, renamed inputs out of order, and two identical labels.
constexpr char sources[] = R"(<Device_Info><ModelName>AVR-X3900H</ModelName>
<DeviceZoneCapabilities><Zone><No>1</No></Zone><InputSource><List>
    <Source><FuncName>SOURCE</FuncName></Source>
</List></InputSource></DeviceZoneCapabilities>
<DeviceZoneCapabilities><Zone><No>0</No></Zone><InputSource><List>
    <Source><FuncName>Blu-ray</FuncName><DefaultName>Blu-ray</DefaultName></Source>
    <Source><FuncName>Media Player</FuncName><DefaultName>Media Player</DefaultName></Source>
    <Source><FuncName>GAME1</FuncName><DefaultName>Game</DefaultName></Source>
</List></InputSource></DeviceZoneCapabilities></Device_Info>)";
constexpr char labels[] = R"(<rx>
<cmd><functionrename>
    <list><name>Media Player</name><rename>Player &amp; TV   </rename></list>
    <list><name>Blu-ray</name><rename>Player &amp; TV</rename></list>
</functionrename></cmd>
<cmd><functiondelete>
    <list><name>SOURCE</name><use>1</use></list>
    <list><name>Media Player</name><use>1</use></list>
    <list><name>Blu-ray</name><use>0</use></list>
</functiondelete></cmd></rx>)";

// Web Control has its own source IDs and an independent list of HDMI choices.
// Neither the source order nor the connector numbers match the IDs.
constexpr char names[] = R"(<SourceRename>
    <Source index="7"><Default>Game</Default><Rename>Game</Rename></Source>
    <Source index="3"><Default>Media Player</Default><Rename>Player &amp; TV</Rename></Source>
    <Source index="8"><Default>Blu-ray</Default><Rename>Player &amp; TV</Rename></Source>
</SourceRename>)";
constexpr char assignments[] = R"(<InputAssign>
    <Source index="3"><Name>Player &amp; TV</Name><HDMI display="3">5</HDMI></Source>
    <Source index="8"><Name>Player &amp; TV</Name><HDMI display="3">6</HDMI></Source>
    <Source index="7"><Name>Game</Name><HDMI display="3">1</HDMI></Source>
    <SelectionList><HDMI><List>
        <Item index="1">-</Item><Item index="6">2</Item><Item index="5">4</Item>
    </List></HDMI></SelectionList>
</InputAssign>)";

inline bool correctInputs(const denon::InputList& inputs) {
    return inputs.size() == 3 && inputs[0].source == "Blu-ray" && inputs[0].label == "Player & TV" &&
           inputs[0].visible == false && inputs[1].source == "Media Player" && inputs[1].visible == true &&
           inputs[1].label == inputs[0].label && inputs[2].source == "GAME1" && inputs[2].label.empty() &&
           !inputs[2].visible.has_value();
}

constexpr char disc[] = "<rx><cmd><zone1>ON</zone1></cmd><cmd><zone1><source>BD</source></zone1></cmd>"
                        "<cmd><zone1><volume>-42.5</volume><dispvalue>37.5</dispvalue></zone1></cmd>"
                        "<cmd><zone1>off</zone1></cmd><cmd><surround>Stereo</surround></cmd></rx>";
constexpr char player[] = "<rx><cmd><zone1>ON</zone1></cmd><cmd><zone1><source>MPLAY</source></zone1></cmd>"
                          "<cmd><zone1><volume>-43.0</volume></zone1></cmd>"
                          "<cmd><zone1>on</zone1></cmd><cmd><surround>Stereo</surround></cmd></rx>";
constexpr char info[] = R"(<rx>
    <cmd><name>GetAudioInfo</name><list><param name="signal">PCM</param>
        <param name="fs">48 kHz</param></list></cmd>
    <cmd><name>GetInputSignal</name><list>
        <param name="inputsigb2" control="2">FL</param>
        <param name="inputsigc2" control="1">C</param>
        <param name="inputsigd2" control="2">FR</param></list></cmd>
    <cmd><name>GetVideoInfo</name><list><param name="hdmisigin">2160p HDR10</param>
        <param name="hdmisigout">1080p</param></list></cmd>
    <cmd><name>GetSurroundParameter</name><list><param name="dyncomp">2</param>
        <param name="loudness" control="0">0</param></list></cmd>
    <cmd><name>GetAudyssey</name><list><param name="dynamicvol">1</param>
        <param name="dynamiceq">1</param></list></cmd>
</rx>)";
constexpr char standby[] = "<rx><cmd><zone1>OFF</zone1></cmd><cmd><zone1><source>BD</source></zone1></cmd>"
                           "<cmd/><cmd/><cmd/></rx>";

inline bool isDisc(const denon::Reading& reading) {
    const auto& z = reading.zone;
    const auto& s = reading.signal;
    return z.power == denon::Power::on && z.input == "BD" && z.volumeDb == -42.5 && z.muted == false &&
           z.listeningMode == "Stereo" && s && s->codec == "PCM" && s->sampleRate == "48 kHz" &&
           s->channels == std::vector<std::string>{"FL", "FR"} && s->hdrIn == "HDR10" && s->hdrOut.empty() &&
           s->hdmiIn == "2160p" && s->hdmiOut == "1080p" && s->compression == denon::Compression::medium &&
           !s->loudness && s->dynamicVolume == denon::DynamicVolume::light && s->dynamicEq == true;
}
} // namespace sample
