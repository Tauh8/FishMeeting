# Settings loaded by dmgbuild. Keep the app and folder labels inside the tiles.
import os

application = os.path.abspath('build/FishMeeting.app')
files = [application, os.path.abspath('Support/安装说明.txt')]
symlinks = {'Applications': '/Applications'}
icon = os.path.join(application, 'Contents/Resources/FishMeeting.icns')
background = os.path.abspath('build/installer.png')
window_rect = ((150, 140), (760, 512))
default_view = 'icon-view'
include_icon_view_settings = True
include_list_view_settings = False
show_icon_preview = False
show_toolbar = show_sidebar = show_status_bar = show_pathbar = False
arrange_by = None
icon_size = 88
text_size = 13
icon_locations = {
    'FishMeeting.app': (196, 189),
    'Applications': (564, 189),
    '安装说明.txt': (653, 364),
}
format = 'UDZO'
