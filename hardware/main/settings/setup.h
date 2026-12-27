#pragma once
#include "updates/session.h"
#include <string>

namespace maintenance::setup {
void restore();
bool configured();
const std::string& network();
bool readEntry(Progress& t, const char* path);
bool pending();
bool save(Progress& t);
void discard();
void review();
} // namespace maintenance::setup
