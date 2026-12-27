idf_component_register(SRCS "../../pack_check.cpp" PRIV_REQUIRES esp_hw_support heap)
include(../../pack_fixture.cmake)
add_ir_fixture(${COMPONENT_LIB} "${PYTHON}")
