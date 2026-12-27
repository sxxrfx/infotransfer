# What has to be true, and what shows it

`./check` proves all of it. The second column is shown by the built app on a real Mac (`tests/app.py`, which fails when a
name here was not shown, or when it shows one that is not here). The third is shown by the core on a pretend Mac
(`src/tests`), the voice (`heart/src/tests.rs`) or the windows from the inside (`tests/windows`).

| Feature | In the built app | Anywhere else |
| --- | --- | --- |
| Read a selection | `selection-text` `selection-web` `selection-shy` `selection-soon` `selection-none` | `a_tap_reads_the_selection_and_the_next_ones_pause_and_go_on`, `a_selection_is_read_wherever_it_is_and_its_words_light_up_in_place` |
| Point at a paragraph | `point-text` `point-seen` `picture-refused` | `without_a_selection_the_paragraph_under_the_pointer_is_read`, `a_place_and_a_part_of_the_screen_can_be_read_by_a_command` |
| Words light up | `marks-show` `marks-move` | `words_light_up_when_they_are_heard_not_when_they_are_sent`, `marks_follow_a_page_that_scrolls_and_go_when_the_word_is_out_of_sight`, "marks lie on the word and its piece" |
| The bar | `bar-crash` `bar-correct` | `the_caption_follows_the_voice`, "every button in the bar does what it says" |
| Less and more | `more-goes-on` | all of `src/tests/sizes.rs` |
| Speed | `speed-slider` | `a_new_speed_goes_on_from_the_same_word`, `speed_and_own_words_and_the_softer_sound_change_what_is_heard`, "sliders move in steps, stay in their range, and up means more" |
| Pause and go on | `pause-hanging-app` | `a_pause_is_silent_at_once_and_goes_on_from_the_same_word`, "it pauses when the Mac sleeps and opens the settings when it is opened again" |
| Stop | `escape-real` | `escape_silences_at_once_and_is_ours_only_while_it_means_something`, `stop_is_silent_at_once_whatever_is_on_its_way`, `the_rules_hold_for_anyone`, both models of `verify-order-of-events` |
| Silence between paragraphs | | `paragraphs_are_apart_as_long_as_the_user_wants` |
| Draw a box | `picture-read` `picture-unready` | `a_box_is_read_while_the_key_is_held_and_after_it`, `text_in_a_picture_is_read_and_marked_where_it_was_seen`, "a box is drawn while the key is held" |
| Passwords | `password-refused` | `passwords_are_never_read_and_nothing_is_said_about_empty_places` |
| Read what was copied | `copied-read` `copied-secret` | `what_was_copied_is_read_unless_it_is_secret_or_no_text` |
| Settings | `settings-stay` | `a_change_counts_at_once_and_is_there_after_the_next_start`, "every word in the sentence has its controls, and each does what it says" |
| Own words | | `own_words_are_taught_corrected_and_forgotten`, "own words are added, corrected, removed and put back" |
| Open at login | `login-says` | `opening_at_login_is_what_macos_says_it_is` |
| The picture in the menu bar | | `the_picture_in_the_menu_bar_can_stay`, "the picture in the menu bar is there while something is read, or always" |
| First launch | `welcome-opens` `welcome-practice` | `the_welcome_comes_once`, `the_practice_sentence_is_read_marked_and_measured`, "the welcome goes through its steps and ends" |
| Open it again | `again-at-once` `again-settings` | `of_copies_that_are_opened_at_once_only_one_runs` |
| Commands | `cli-closed` `cli-help` `cli-wrong` `cli-stdin` `cli-private` | `every_command_in_the_list_is_there_and_no_other_is`, `terminal_words_become_commands` |
| Drive other apps | `drive-on` `drive-off` | `driving_other_apps_is_a_child_that_ends_with_the_app` |
| Safe settings | `safe-damaged` `safe-kept` | all of `src/tests/keeping.rs` |
| Waiting | `waiting-small` `waiting-after` `waiting-idle` | `it_waits_alone_and_does_nothing`, `a_long_pause_lets_the_voice_and_the_speakers_go` |
| Permission | `permission-missing` `permission-voice` | `the_key_works_as_soon_as_macos_allows_it_and_is_quiet_without`, `the_right_list_opens_in_system_settings` |
| When it cannot read | | `it_says_plainly_what_it_cannot_read`, `an_output_that_never_starts_is_reported_and_holds_nothing_up` |
| Quit | `quit-command` `quit-button` | `quitting_closes_the_sound_first_and_waits_for_nobody`, `quitting_ends_every_window_program` |

**Shown by nothing, because it would be seen or heard, or needs a person:**

- A real press of the key. The tests tell the app that the key was pressed; that macOS passes it on is read from macOS's own list.
- That it sounds right to the ear.
- A box on the real screen: it would have to lie on something that the user sees. The letters in a picture are read by the
  same helper from a window under the wallpaper, and all around it is tried on the pretend Mac.
- The words of a picture that light up on the real screen, for the same reason.
- Turning on "Open when I log in", a click on the picture in the menu bar, and "Open the list" in System Settings.
