# Only public, named pages can enter the firmware. Home is the entry page.
set(dial_pages home favorites handsets handset scenes keypad settings network receiver remote step observer playback shortcuts)
set(dial_menus switches ir compression shortcuts pairing bluetooth)

function(wheel_sources directory variable)
    set(files "${directory}/room.json" "${directory}/scenes.json" "${directory}/display.json")
    foreach(page IN LISTS dial_pages)
        list(APPEND files "${directory}/pages/${page}.json")
    endforeach()
    foreach(menu IN LISTS dial_menus)
        list(APPEND files "${directory}/pages/menu_${menu}.json")
    endforeach()
    set(${variable} "${files}" PARENT_SCOPE)
endfunction()
