extends Node

## Demo player that loads audio files via DoriResourceFormatLoader
## and plays them in a loop with basic controls.

const SUPPORTED_EXTS := [
	"wav", "wave", "ogg", "oga", "mp3", "flac",
	"aac", "m4a", "mp4", "opus", "wma", "aiff", "aif"
]

var _player: AudioStreamPlayer
@export var _label: Label
@export var _btn_load: Button
@export var _btn_play: Button
@export var _btn_stop: Button
var _file_dialog: FileDialog
@export var _current_file_label: Label

func _ready() -> void:
	_setup_ui()
	_player = AudioStreamPlayer.new()
	add_child(_player)

func _setup_ui() -> void:
	# Load button
	_btn_load.pressed.connect(_on_load_pressed)

	# Play / Stop row

	_btn_play.disabled = true
	_btn_play.pressed.connect(_on_play_pressed)

	_btn_stop.disabled = true
	_btn_stop.pressed.connect(_on_stop_pressed)

	# Status
	_label.text = "Build the extension, then load a file."

	# File dialog
	_file_dialog = FileDialog.new()
	_file_dialog.title = "Open Audio File"
	_file_dialog.file_mode = FileDialog.FILE_MODE_OPEN_FILE
	_file_dialog.access = FileDialog.ACCESS_FILESYSTEM
	_file_dialog.file_selected.connect(_on_file_selected)

	# Build extension filter: "*.wav, *.mp3, ..."
	var filters := PackedStringArray()
	var ext_parts: Array[String] = []
	for ext in SUPPORTED_EXTS:
		ext_parts.append("*.%s" % ext)
	filters.append("Audio Files (%s)" % ", ".join(ext_parts))
	filters.append("All Files (*)")
	_file_dialog.filters = filters

	add_child(_file_dialog)

func _on_load_pressed() -> void:
	_file_dialog.popup_centered(Vector2i(500, 500))

func _on_file_selected(full_path: String) -> void:
	var project_dir := ProjectSettings.globalize_path("res://")
	var inside_project := full_path.begins_with(project_dir)

	var stream: DoriAudioStream

	if inside_project:
		# For files inside the project, use the resource loader (cached).
		var res_path := "res://" + full_path.trim_prefix(project_dir)
		stream = load(res_path) as DoriAudioStream
	else:
		# For files outside the project, decode directly.
		stream = DoriAudioStream.new()
		if not stream.load_file(full_path):
			_label.text = "Failed to decode: %s" % full_path.get_file()
			printerr("Failed to decode audio: ", full_path)
			return

	if stream == null:
		_label.text = "Failed to load: %s" % full_path.get_file()
		printerr("Failed to load audio: ", full_path)
		return

	_player.stream = stream
	_current_file_label.text = full_path.get_file()
	_btn_play.disabled = false
	_btn_stop.disabled = false
	_label.text = "Loaded: %s (%.2f s)" % [full_path.get_file(), stream.get_length()]

	if inside_project:
		_label.text += " [cached]"

func _on_play_pressed() -> void:
	if _player.stream != null:
		_player.play()
		_label.text = "Playing..."

func _on_stop_pressed() -> void:
	_player.stop()
	_label.text = "Stopped"
