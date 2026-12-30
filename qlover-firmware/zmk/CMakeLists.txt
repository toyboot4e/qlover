if(NOT CONFIG_ZMK_BEHAVIOR_QLOVER)
  return()
endif()

if(CONFIG_CPU_CORTEX_M0 OR CONFIG_CPU_CORTEX_M0PLUS)
  set(target thumbv6m-none-eabi)
elseif(CONFIG_CPU_CORTEX_M3)
  set(target thumbv7m-none-eabi)
elseif(CONFIG_CPU_CORTEX_M4)
  set(target thumbv7em-none-eabi)
elseif(CONFIG_CPU_CORTEX_M33)
  set(target thumbv8m.main-none-eabi)
else()
  message(FATAL_ERROR "qlover does not run on this processor")
endif()
if(CONFIG_FP_HARDABI)
  string(APPEND target hf)
endif()

get_filename_component(root ${CMAKE_CURRENT_LIST_DIR}/../.. ABSOLUTE)
set(library ${root}/target/${target}/firmware/libqlover_firmware.a)

# Cargo knows whether the library is up to date.
add_custom_target(
  qlover_cargo
  COMMAND cargo build --quiet -p qlover-firmware --profile firmware --target ${target}
  WORKING_DIRECTORY ${root}
  BYPRODUCTS ${library}
  USES_TERMINAL)
add_library(qlover_engine STATIC IMPORTED GLOBAL)
set_target_properties(qlover_engine PROPERTIES IMPORTED_LOCATION ${library})
add_dependencies(qlover_engine qlover_cargo)

zephyr_include_directories(include)
zephyr_library()
zephyr_library_include_directories(${root}/qlover-firmware/include ${APPLICATION_SOURCE_DIR}/include)
zephyr_library_sources(src/behavior_steno.c)
zephyr_link_libraries(qlover_engine)

if(CONFIG_QLOVER_TABLE_ADDRESS EQUAL 0)
  get_filename_component(table ${CONFIG_QLOVER_TABLE} ABSOLUTE BASE_DIR ${ZMK_CONFIG})
  if(NOT EXISTS ${table})
    message(FATAL_ERROR "${table} does not exist: write it with `qlover export`")
  endif()
  zephyr_library_sources(src/table.S)
  set_source_files_properties(
    src/table.S PROPERTIES COMPILE_DEFINITIONS "QLOVER_TABLE_PATH=\"${table}\"" OBJECT_DEPENDS ${table})
endif()
