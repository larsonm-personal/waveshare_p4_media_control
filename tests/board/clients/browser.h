#pragma once
#include "host.h"
#include "peripherals/network.h"
namespace ota_trial::lan {
std::string peerFingerprint();
int signIn(Client client, File& requestFile);
void upload(File& requestFile);
bool readSettings(File& requestFile);
int sendSettings(File& requestFile);
void forgetClient();

void sendGesture(std::string_view command);
void follow();
} // namespace ota_trial::lan
