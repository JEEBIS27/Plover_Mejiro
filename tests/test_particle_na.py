"""Run with: python -m unittest discover -s tests -v (requires Plover)."""

import contextlib
import configparser
import io
import os
from importlib.metadata import EntryPoint, entry_points
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from plover import system
from plover.dictionary.json_dict import JsonDictionary
from plover.formatting import Formatter
from plover.registry import registry
from plover.steno import Stroke
from plover.steno_dictionary import StenoDictionary, StenoDictionaryCollection
from plover.translation import Translation, Translator
from plover_python_dictionary import PythonDictionary

from Mejiro import engine as native
from Mejiro.formatting import EngineExtension, NativeFormatter
from Mejiro.dictionaries.default import func, recording
from Mejiro.dictionaries.default.settings import COMMA, PARTICLE_KEY_LIST
from Mejiro.dictionaries.default.translate import kana_to_typing_output
from Mejiro.dictionaries.default.verb import (
    AUXILIARY_VERB_EXCEPTION_MAP, AUXILIARY_VERB_LEFT_MAP,
    AUXILIARY_VERB_RIGHT_MAP, DESU_CONJUGATE_MAP,
)

ROOT = Path(__file__).resolve().parents[1]
DICTIONARIES = ROOT / "Mejiro/dictionaries/default"


class Output:
    def __init__(self):
        self.text = ""
        self.combos = []

    def send_string(self, text):
        self.text += text

    def send_backspaces(self, count):
        self.text = self.text[:-count]

    def send_key_combination(self, combo):
        self.combos.append(combo)
        if combo == "BackSpace":
            self.text = self.text[:-1]


class ParticleTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # Load real entry points without importing optional Qt GUI plugins.
        for group in ("meta", "macro"):
            for entry in entry_points(group="plover." + group):
                registry.register_plugin(group, entry.name, entry.load())
        config = configparser.ConfigParser()
        config.read(ROOT / "setup.cfg")
        for group in ("system", "meta", "macro"):
            value = config["options.entry_points"]["plover." + group].strip()
            for entry in value.splitlines():
                name, target = map(str.strip, entry.split("=", 1))
                plugin = EntryPoint(name=name, value=target, group="plover." + group)
                registry.register_plugin(group, name, plugin.load())
        system.setup("Mejiro")
        cls.dictionary = PythonDictionary.load(str(DICTIONARIES / "mejiro.py"))
        cls.commands = JsonDictionary.load(str(DICTIONARIES / "mejiro_commands.json"))

    def setUp(self):
        self.module = native
        self.module.is_typing_mode = False
        self.module.typing_mode = 0
        func.LAST_VOWEL_STROKE = ""
        recording.active_recording_macros.clear()
        recording.recording_macro_order.clear()
        recording.macro_values.update({key: "" for key in recording.macro_KEYS})
        self.make_engine()

    def make_engine(self, extra=None):
        self.output = Output()
        self.formatter = Formatter()
        self.formatter.set_output(self.output)
        self.translator = Translator()
        dictionaries = ([extra] if extra is not None else []) + [self.commands, self.dictionary]
        self.translator.set_dictionary(StenoDictionaryCollection(dictionaries))
        self.translator.set_min_undo_length(100)
        self.adapter = NativeFormatter(self.formatter)
        self.translator.add_listener(self.adapter.format)

    def stroke(self, *strokes):
        with contextlib.redirect_stdout(io.StringIO()):
            for raw in strokes:
                self.translator.translate(Stroke(raw))
        return self.output.text

    def test_postfix_rewrite_and_undo_use_plover_history(self):
        for keys, expected in [
            (("AU-*",), "はなしておもう"),
            (("TNA-S",), "はなしだす"),
            (("TU-TNU*", "-SKI"), "はなしつづけている"),
            (("NA-ST",), "おはなしになる"),
            (("n-n*",), "はなしていない"),
        ]:
            with self.subTest(strokes=keys):
                self.make_engine()
                self.assertEqual(self.stroke("TKA-NA*", *keys), expected)
                for _ in keys:
                    self.stroke("-U")
                self.assertEqual(self.output.text, "はなす")
        self.make_engine()
        self.assertEqual(self.stroke("-SY", "-n*"), "しくない")
        self.make_engine()
        self.assertEqual(self.stroke("TKA-NA*", "-n", "AU-*"), "はなすおもう")
        self.make_engine()
        self.assertEqual(self.stroke("TKA-NA*", "KA-", "AU-*"), "はなすかおもう")

    def test_explicit_continuative_survives_a_following_verb_and_undo(self):
        for verb in ("TNIA-*", "tk-*"):
            with self.subTest(verb=verb):
                self.make_engine()
                self.assertEqual(self.stroke("TKIntk-K", "TUntk-KN", verb), "ひきつぎできる")
                self.assertEqual(self.stroke("-k*"), "ひきつぎできます")
                self.assertEqual(self.stroke("-U", "-U"), "ひきつぎ")
        self.make_engine()
        self.assertEqual(self.stroke("TKI-K", "TU-KN", "TNIA-*"), "ひきついでできる")

    def test_postfix_romaji_counts_host_kana_and_restores_the_old_suffix(self):
        native.is_typing_mode = True
        sent, erased = [], []
        self.adapter.output.output = self.adapter.output.output._replace(
            send_string=sent.append, send_backspaces=erased.append)
        self.stroke("TKA-NA*", "AU-*", "-U")
        self.assertEqual(sent, ["hanasu", "shiteomou", "su"])
        self.assertEqual(erased, [1, 5])

    def test_postfix_with_held_strokes_and_flush_boundary(self):
        for depth in (1, 2):
            with self.subTest(depth=depth):
                self.make_engine()
                self.adapter.stroke_delay = depth
                self.stroke("TKA-NA*", "AU-*", "-U")
                self.assertEqual(self.stroke("-n"), "はなす")
                self.assertEqual(self.stroke("AU-*", "-n"), "はなすおもう")
                self.make_engine()
                self.adapter.stroke_delay = depth
                self.assertEqual(self.stroke("TKA-NA*", "AU-*", "-n"), "はなしておもう")
                self.assertEqual(self.stroke("-U"), "はなす")

    def test_small_undo_history_also_keeps_each_held_stroke(self):
        self.translator.remove_listener(self.adapter.format)
        self.translator.add_listener(self.formatter.format)
        self.translator.set_min_undo_length(1)
        engine = SimpleNamespace(
            _formatter=self.formatter, _translator=self.translator, config={"undo_levels": 1}
        )
        with patch.dict(os.environ, {"MEJIRO_STROKE_DELAY": "3"}):
            extension = EngineExtension(engine)
            extension.start()
            try:
                self.assertEqual(self.stroke("KA-", "SI-", "TU-", "TA-"), "か")
                self.translator.set_min_undo_length(1)
                self.assertEqual(self.stroke("-U", "-U", "-U"), "か")
                self.assertFalse(extension.adapter.held)
                self.assertEqual(self.stroke("-U"), "")
            finally:
                extension.stop()

    def test_releasing_fifo_and_undo_before_send(self):
        self.adapter.stroke_delay = 2
        self.assertEqual(self.stroke("KA-"), "")
        self.assertEqual(self.stroke("SI-"), "")
        self.assertEqual(self.stroke("TU-"), "か")
        self.assertEqual(self.stroke("-U"), "か")
        self.assertEqual(self.stroke("-n"), "かし")
        self.assertEqual(self.stroke("-U"), "か")
        self.stroke("-n")
        self.assertEqual(self.output.combos[-1:], ["Return"])

    def test_one_hand_switching_and_opposite_hand_fallback(self):
        self.assertEqual(self.stroke("#STKNYIAUntk-", "#KAU-"), "こと")
        self.assertEqual(self.stroke("-STKNYIAUntk*", "-TAU*", "-U"), "ことところう")
        self.assertEqual(self.stroke("KA-TA", "-U"), "ことところう")
        self.assertEqual(self.stroke("KA-"), "ことところうか")

    def test_one_hand_i_and_ia_are_phonetic_without_symbol(self):
        for switch, strokes in [
            ("#STKNYIAUntk-", ["KI-", "KIA-", "KIn-", "KIAt-", "#KI-", "#KIA-", "#TIA-", "#TIAn-"]),
            ("-STKNYIAUntk*", ["-KI", "-KIA", "-KIn", "-KIAt", "-KI*", "-KIA*", "-TIA*", "-TIAn*"]),
        ]:
            with self.subTest(switch=switch):
                self.make_engine()
                self.assertEqual(self.stroke(switch, *strokes), "きけきんけつときけててててない")

    def test_one_hand_undo_and_backspace_keep_selected_hand(self):
        for switch, kana, undo, backspace in [
            ("#STKNYIAUntk-", "KI-", "#U-", "#AU-"),
            ("-STKNYIAUntk*", "-KI", "-U*", "-AU*"),
        ]:
            with self.subTest(switch=switch):
                self.make_engine()
                self.assertEqual(self.stroke(switch, kana, undo), "")
                self.stroke(undo)  # Empty history must retain the selected hand too.
                self.assertEqual(self.translator.get_state().translations[-1]._mejiro_state.vowel >> 4,
                                 1 if switch.startswith("#") else 2)
                self.assertEqual(self.stroke(kana), "き")
                self.stroke(backspace)
                self.assertIn("BackSpace", self.output.combos)
                self.assertEqual(self.translator.get_state().translations[-1]._mejiro_state.vowel >> 4,
                                 1 if switch.startswith("#") else 2)

    def test_one_hand_undo_restores_pending_sokuon_in_romaji(self):
        native.is_typing_mode = True
        for switch, first, second, undo, following in [
            ("#STKNYIAUntk-", "KAtk-", "KA-", "#U-", "TA-"),
            ("-STKNYIAUntk*", "-KAtk", "-KA", "-U*", "-TA"),
        ]:
            with self.subTest(switch=switch):
                self.make_engine()
                self.assertEqual(self.stroke(switch, first, second), "kakka")
                erased = []
                self.adapter.output.output = self.adapter.output.output._replace(send_backspaces=erased.append)
                self.stroke(undo, following)
                self.assertEqual(erased, [2])
                self.assertEqual(self.translator.get_state().translations[-1]._mejiro_body, "った")

    def test_left_symbol_key_is_the_one_hand_abbreviation_key(self):
        self.assertEqual(self.stroke("#STKNYIAUntk-", "#-", "#n-", "#KAUntk-"), "しないことは")

    def test_one_hand_switch_flushes_pending_sokuon_and_undo_keeps_hand(self):
        native.is_typing_mode = True
        self.assertEqual(self.stroke("#STKNYIAUntk-", "KAtk-"), "ka")
        self.assertEqual(self.stroke("-STKNYIAUntk*"), "kaltsu")
        self.assertEqual(self.stroke("-KA"), "kaltsuka")
        sent, erased = [], []
        self.adapter.output.output = self.adapter.output.output._replace(
            send_string=sent.append, send_backspaces=erased.append)
        self.stroke("-U*", "-U*", "-TA")
        self.assertEqual(erased, [1, 1])
        self.assertEqual(sent, ["tta"])
        self.assertEqual(self.translator.get_state().translations[-1]._mejiro_state.vowel >> 4, 2)

    def test_stn_without_vowel_keeps_only_extra_sound(self):
        for raw, expected in (("STN-", ""), ("STNtk-", "っ"),
                              ("STNntk-", "ー"), ("KAntk-STNtk", "かーっ")):
            with self.subTest(raw=raw):
                self.make_engine()
                self.assertEqual(self.stroke(raw), expected)

    def test_requested_examples(self):
        self.assertEqual(self.stroke("n-*", "k-k"), "しているのが")
        self.make_engine()
        self.assertEqual(self.stroke("-k*", "k-k"), "しますのが")

    def test_visible_conjugation_examples(self):
        examples = {
            "-*": "する", "-n*": "しない", "-t*": "した", "-nt*": "しなかった",
            "-nk*": "しません", "-tk*": "しました", "t-*": "させる",
            "k-*": "される", "nk-*": "してしまう", "nt-*": "しやすい",
            "nt-n*": "しにくい", "nt-t*": "したい", "nt-nt*": "してほしい",
            "n-n*": "していない", "n-t*": "していた", "n-k*": "しています",
            "TKAtk-KU*": "はたらける",
        }
        for raw, text in examples.items():
            with self.subTest(raw=raw):
                self.make_engine()
                self.assertEqual(self.stroke(raw, "k-k"), text + "のが")

    def test_every_conjugation_for_each_verb_class(self):
        right_keys = ("", "n", "t", "k", "nt", "nk", "tk", "ntk")
        expectations = dict.fromkeys(right_keys, ("のが",) * 8)
        for stem in ("-", "K-", "I-K", "A-ST", "TKA-TA", "SI-SNI", "TN-KIA", "TA-SKNA"):
            left_stem, right_stem = stem.split("-")
            for left, suffixes in expectations.items():
                for right, suffix in zip(right_keys, suffixes):
                    raw = left_stem + left + "-" + right_stem + right + "*"
                    with self.subTest(stroke=raw):
                        self.make_engine()
                        before = self.stroke(raw)
                        self.assertTrue(before)
                        self.assertEqual(self.stroke("k-k"), before + suffix)

    def test_implicit_verbs_without_asterisk(self):
        for raw in ("KA-K", "-SKNI", "-TNIA"):
            with self.subTest(raw=raw):
                self.make_engine()
                before = self.stroke(raw)
                self.assertTrue(before)
                self.assertEqual(self.stroke("k-k"), before + "のが")

    def test_all_desu_forms(self):
        for right in DESU_CONJUGATE_MAP:
            with self.subTest(right=right):
                self.make_engine()
                before = self.stroke("-TN" + right)
                suffix = "のが"
                self.assertEqual(self.stroke("k-k"), before + suffix)

    def test_all_particle_combinations(self):
        for left in PARTICLE_KEY_LIST:
            for right in PARTICLE_KEY_LIST:
                if not left and not right:
                    continue
                with self.subTest(left=left, right=right):
                    self.make_engine()
                    # A prior verb must never leak through an intervening particle.
                    before = self.stroke("n-*", left + "-" + right)
                    self.assertEqual(self.stroke("k-k"), before + "のが")

    def test_comma_variant_and_boundary(self):
        self.assertEqual(self.stroke("n-*", "#k-k"), "しているのが" + COMMA)
        self.assertEqual(self.stroke("k-k"), "しているのが" + COMMA + "のが")
        self.make_engine()
        self.assertEqual(self.stroke("#k-k", "k-k"), "のが" + COMMA + "のが")
        self.make_engine()
        self.assertEqual(self.stroke("k-k", "#k-k"), "のがのが" + COMMA)

    def test_unknown_kana_does_not_guess_part_of_speech(self):
        for raw, text in (("KA-STU", "かる"), ("KI-STIA", "きれ"), ("NA-", "な")):
            with self.subTest(raw=raw):
                self.make_engine()
                self.assertEqual(self.stroke("n-*", raw, "k-k"), "している" + text + "のが")

    def test_undo_restores_context(self):
        self.assertEqual(self.stroke("n-*", "k-k", "-U", "#k-k"), "しているのが" + COMMA)
        self.make_engine()
        self.assertEqual(self.stroke("k-k", "n-*", "-U", "k-k"), "のがのが")
        self.make_engine()
        self.assertEqual(self.stroke("n-*", "KA-", "-U", "k-k"), "しているのが")

    def test_undo_without_history_erases_two_characters(self):
        self.output.text = "abcd"
        self.assertEqual(self.stroke("-U"), "ab")
        self.assertEqual(self.stroke("-U"), "")
        self.output.text = "xyz"
        self.assertEqual(self.stroke("KA-", "-U"), "xyz")
        self.assertEqual(self.stroke("-U"), "x")

    def test_state_reset_drops_context(self):
        self.stroke("n-*")
        self.translator.clear_state()
        self.assertEqual(self.stroke("k-k"), "しているのが")

    def test_lookups_do_not_change_grammar(self):
        self.stroke("n-*")
        with contextlib.redirect_stdout(io.StringIO()):
            for raw in ("k-k", "-nt", "-k", "KA-", "ntk-t*", "k-nk") * 3:
                self.dictionary.get((raw,))
        self.assertEqual(self.stroke("k-k"), "しているのが")

    def test_same_stroke_word_particle_uses_local_context(self):
        self.assertEqual(self.stroke("n-*", "KAk-k"), "しているかのが")
        self.assertEqual(self.stroke("k-k"), "しているかのがのが")
        self.make_engine()
        self.assertEqual(self.stroke("NAk-k", "k-k"), "なのがのが")

    def test_abstract_copula(self):
        for raw, expected in (("Kn-T", "ことであるのが"), ("Kn-Tn", "ことだったのが"),
                              ("K-Tn", "ことなのが"), ("Kk-Tk", "ことのがのが")):
            with self.subTest(raw=raw):
                self.make_engine()
                self.assertEqual(self.stroke(raw, "k-k"), expected)

    def test_typing_modes(self):
        for mode in (0, 1):
            with self.subTest(mode=mode):
                self.make_engine()
                self.module.typing_mode = mode
                self.module.is_typing_mode = True
                expected = kana_to_typing_output("しているのが" + COMMA, mode)
                self.assertEqual(self.stroke("n-*", "#k-k"), expected)

    def test_typing_mode_switch_preserves_context(self):
        self.assertEqual(self.stroke("n-*", "#-*", "k-k"), "しているnoga")

    def test_retired_macro_does_not_capture_typing(self):
        self.stroke("#n*", "n-*", "k-k", "#-*")
        self.assertFalse(recording.active_recording_macros)
        self.assertFalse(any(recording.macro_values.values()))


    def test_conversion_function_keys(self):
        self.stroke("#-n", "#n-", "#n-n")
        self.assertEqual(self.output.combos, ["F6", "F7", "F8"])


    def test_unrendered_auto_particle_does_not_record(self):
        self.stroke("#n*")
        self.dictionary.get(("k-k",))
        self.assertEqual(recording.macro_values["n"], "")

    def test_user_dictionary_overrides_are_unknown(self):
        override = StenoDictionary()
        override[("n-*",)] = "{^しいたけ^}"
        self.make_engine(override)
        self.assertEqual(self.stroke("n-*", "k-k"), "しいたけのが")

    def test_user_multistroke_dictionary_still_works(self):
        override = StenoDictionary()
        override[("n-*", "k-k")] = "{^登録済みの語句^}"
        self.make_engine(override)
        self.assertEqual(self.stroke("n-*", "k-k"), "登録済みの語句")
        self.assertEqual(self.stroke("k-k"), "登録済みの語句のが")

    def test_user_map_override_is_unknown(self):
        self.module.USERS_MAP["n-*"] = "きれい"
        try:
            self.assertEqual(self.stroke("n-*", "k-k"), "きれいのが")
        finally:
            del self.module.USERS_MAP["n-*"]

    def test_cursor_operation_breaks_context(self):
        self.assertEqual(self.stroke("n-*", "-A", "k-k"), "しているのが")
        self.assertEqual(self.output.combos, ["Left"])

    def test_native_vowels_undo_and_lookup_are_isolated(self):
        self.assertEqual(self.stroke("KI-"), "き")
        for raw in ("KU-", "TNYIUtk-", "#n*", "#-*"):
            self.dictionary.get((raw,))
        self.assertFalse(native.is_typing_mode)
        self.assertFalse(recording.active_recording_macros)
        self.assertEqual(self.stroke("KN-K"), "きぎく")
        self.assertEqual(self.stroke("KU-", "-U", "KN-K"), "きぎいてぎく")

    def test_native_user_map_typing_uses_rust(self):
        native.USERS_MAP["n-*"] = "あめりか"
        native.is_typing_mode = True
        try:
            self.assertEqual(self.stroke("n-*"), "amerika")
        finally:
            del native.USERS_MAP["n-*"]

    def test_native_repeater_without_recording(self):
        self.assertEqual(self.stroke("n-*", "#-"), "しているしている")
        self.assertFalse(any(recording.macro_values.values()))

    def test_repeater_flushes_pending_sokuon_before_replaying_resolved_text(self):
        for mode, ka, tsu, ta in ((0, "ka", "ltsu", "ta"), (1, "t", "Z", "q")):
            for delay in (0, 2):
                with self.subTest(mode=mode, delay=delay):
                    self.make_engine()
                    self.adapter.stroke_delay = delay
                    native.is_typing_mode = True
                    native.typing_mode = mode
                    self.assertEqual(self.stroke("KAtk-", "#-"), ka + tsu + ka)
                    repeated = self.translator.get_state().translations[-1]
                    self.assertEqual(repeated._mejiro_body, "っか")
                    self.assertFalse(repeated._mejiro_state.pending_sokuon)
                    self.assertEqual(self.stroke("#-", "TA-", "#-*"), ka + (tsu + ka) * 2 + ta)

    def test_undo_repeat_restores_pending_sokuon(self):
        native.is_typing_mode = True
        sent, erased = [], []
        self.adapter.output.output = self.adapter.output.output._replace(
            send_string=sent.append, send_backspaces=erased.append)
        self.stroke("KAtk-", "#-", "-U", "TA-")
        self.assertEqual(erased, [2])
        self.assertEqual("".join(sent), "kaltsukatta")

    def test_native_pending_sokuon_undo(self):
        native.is_typing_mode = True
        self.stroke("KAtk-")
        self.assertEqual(self.output.text, "ka")
        self.assertEqual(self.translator.get_state().translations[-1]._mejiro_body, "か")
        self.assertTrue(self.translator.get_state().translations[-1]._mejiro_state.pending_sokuon)
        self.dictionary.get(("KI-",))
        self.stroke("KA-")
        self.assertEqual(self.output.text, "kakka")
        self.assertEqual(self.translator.get_state().translations[-1]._mejiro_body, "っか")
        erased = []
        self.adapter.output.output = self.adapter.output.output._replace(send_backspaces=erased.append)
        self.stroke("-U", "TA-")
        self.assertEqual(erased, [2])
        self.assertEqual(self.translator.get_state().translations[-1]._mejiro_body, "った")

    def test_typing_toggle_flushes_pending_sokuon_before_switching(self):
        for mode, ka, tsu in ((0, "ka", "ltsu"), (1, "t", "Z")):
            for delay in (0, 2):
                with self.subTest(mode=mode, delay=delay):
                    self.make_engine()
                    self.adapter.stroke_delay = delay
                    native.is_typing_mode = True
                    native.typing_mode = mode
                    self.assertEqual(self.stroke("KAtk-", "#-*"), ka + tsu)
                    toggle = self.translator.get_state().translations[-1]
                    self.assertEqual(toggle._mejiro_body, "っ")
                    self.assertFalse(toggle._mejiro_state.pending_sokuon)
                    self.assertFalse(native.is_typing_mode)
                    sent, erased = [], []
                    self.adapter.output.output = self.adapter.output.output._replace(
                        send_string=sent.append, send_backspaces=erased.append)
                    self.stroke("-U")
                    self.assertEqual(erased, [1])
                    self.assertFalse(native.is_typing_mode)
                    self.assertFalse(self.translator.get_state().translations[-1]._mejiro_state.pending_sokuon)
                    self.stroke("TA-", "#-*")
                    self.assertEqual(sent, ["た"])

    def test_romaji_user_dictionary_keeps_literal_n_and_q(self):
        native.is_typing_mode = True
        native.USERS_MAP["KA"] = "QMKとNISA"
        try:
            self.assertEqual(self.stroke("KA"), "QMKtoNISA")
        finally:
            del native.USERS_MAP["KA"]

    def test_romaji_undo_counts_kana_not_sent_keys(self):
        native.is_typing_mode = True
        sent, erased = [], []
        self.adapter.output.output = self.adapter.output.output._replace(
            send_string=sent.append, send_backspaces=erased.append)
        native.USERS_MAP["KA"] = "では"
        try:
            self.stroke("KA")
            self.assertEqual(self.translator.get_state().translations[-1]._mejiro_body, "では")
            self.stroke("-U")
        finally:
            del native.USERS_MAP["KA"]
        self.assertEqual(sent, ["deha"])
        self.assertEqual(erased, [2])

    def test_romaji_multistroke_revision_and_undo_use_kana_suffix(self):
        native.is_typing_mode = True
        extra = StenoDictionary()
        extra[("KA", "KI")] = self.dictionary.get(("TA",))
        self.make_engine(extra)
        sent, erased = [], []
        self.adapter.output.output = self.adapter.output.output._replace(
            send_string=sent.append, send_backspaces=erased.append)
        native.USERS_MAP.update({"KA": "では", "TA": "である"})
        try:
            self.stroke("KA", "KI")
            self.assertEqual(sent, ["deha", "aru"])
            self.assertEqual(erased, [1])
            self.stroke("-U")
            self.assertEqual(sent, ["deha", "aru", "ha"])
            self.assertEqual(erased, [1, 2])
        finally:
            del native.USERS_MAP["KA"]
            del native.USERS_MAP["TA"]

    def test_typing_literal_user_dictionary_is_not_transliterated(self):
        native.is_typing_mode = True
        extra = StenoDictionary()
        extra[("KA",)] = "{^では^}"
        self.make_engine(extra)
        self.assertEqual(self.stroke("KA"), "では")

    def test_typing_toggle_in_one_batch_uses_each_translation_mode(self):
        native.is_typing_mode = True
        sent = []
        self.adapter.output.output = self.adapter.output.output._replace(send_string=sent.append)
        translations = [Translation([Stroke(raw)], self.dictionary.get((raw,)))
                        for raw in ("KA-", "#-*", "KA-")]
        self.adapter.format([], translations, [])
        self.assertEqual(sent, ["ka", "か"])

    def test_native_vowel_revision_through_plover(self):
        for raw, expected in (("STKNYk-", "ゔぁ"), ("STKNIUntk-", "てゅー"),
                              ("STKNYIUntk-", "ゔゅー"), ("TNYIUntk-", "どぅー"),
                              ("TNYIAUntk-", "づぉー"), ("STNYk-", "ぅぁ")):
            with self.subTest(stroke=raw):
                self.make_engine()
                self.assertEqual(self.stroke(raw), expected)

    def test_plain_particle_conversion_is_stateless(self):
        for _ in range(3):
            self.assertEqual(func.joshi("k", "k"), "な")
            self.assertEqual(func.joshi("k", "nk"), "な" + COMMA)

    def test_shifted_particle_in_typing_mode(self):
        self.module.is_typing_mode = True
        self.assertEqual(self.stroke("n-*", "#k-k"), kana_to_typing_output("しているのが" + COMMA, 0))


    def test_multiple_translations_in_one_format_call(self):
        with contextlib.redirect_stdout(io.StringIO()):
            translations = [Translation([Stroke(raw)], self.dictionary.get((raw,)))
                            for raw in ("n-*", "k-k")]
        self.adapter.format([], translations, [])
        self.assertEqual(self.output.text, "しているのが")
        # Plover logs must also be able to display the custom action.
        self.assertTrue(hasattr(translations[-1], "_mejiro_state"))

    def test_repeater_repeats_resolved_particle(self):
        self.assertEqual(self.stroke("k-k", "#-", "#-"), "のがのがのが")
        self.assertEqual(self.stroke("k-k"), "のがのがのがのが")
        self.make_engine()
        self.assertEqual(self.stroke("n-*", "k-k", "#-", "#-"), "しているのがのがのが")
        self.assertEqual(self.stroke("k-k"), "しているのがのがのがのが")

    def test_repeater_still_repeats_normal_output(self):
        self.assertEqual(self.stroke("n-*", "#-", "k-k"), "しているしているのが")

    def test_he_ka_visible_examples(self):
        examples = {
            "n-*": "しているか", "-k*": "しますか", "-nk*": "しませんか",
            "nt-t*": "したいか", "ntk-k*": "しましょうか", "ntk-ntk*": "しようか",
            "-TN": "ですか", "-TNt": "でしたか", "-TNk": "でしょうか",
            "K-T": "ことか", "SKN-N": "ものか", "K-KAU": "ここへ",
            "T-ST": "ところへ", "N-N": "なにか",
            "TN-STIA": "どれか", "KA-": "かへ",
        }
        for raw, expected in examples.items():
            with self.subTest(stroke=raw):
                self.make_engine()
                self.assertEqual(self.stroke(raw, "nk-t" if expected.endswith("へ") else "nk-nk"), expected)

    def test_he_ka_every_verb_conjugation(self):
        right_keys = ("", "n", "t", "k", "nt", "nk", "tk", "ntk")
        expectations = dict.fromkeys(right_keys, ("か",) * 8)
        for stem in ("-", "K-", "I-K", "A-ST", "TKA-TA", "SI-SNI", "TN-KIA", "TA-SKNA"):
            left_stem, right_stem = stem.split("-")
            for left, suffixes in expectations.items():
                for right, suffix in zip(right_keys, suffixes):
                    raw = left_stem + left + "-" + right_stem + right + "*"
                    with self.subTest(stroke=raw):
                        self.make_engine()
                        before = self.stroke(raw)
                        self.assertEqual(self.stroke("nk-nk"), before + suffix)

    def test_nk_all_right_suffixes(self):
        for raw in ("KA-", "K-KAU", "K-T", "N-N", "n-*"):
            for keys, suffix in zip(("", "n", "t", "k", "tk", "nt", "nk", "ntk"),
                                    ("を", "より", "へ", "への", "よりも", "くらい", "か", "による")):
                with self.subTest(raw=raw, keys=keys):
                    self.make_engine()
                    before = self.stroke(raw)
                    expected = "のを" if raw == "n-*" and not keys else suffix
                    self.assertEqual(self.stroke("nk-" + keys), before + expected)


    def test_abstract_attached_and_separate_particles_agree(self):
        for stem in ("K-T", "SKN-N", "K-KAU", "T-ST", "N-N", "TN-STIA",
                     "SK-KAU", "SK-NAU", "K-NAU", "KY-NAU",
                     "SK-SKNAU*", "SK-TAU*", "K-STN*", "Y-STN*", "S-NA"):
            for left, rights in (("ntk", PARTICLE_KEY_LIST), ("k", ("k", "nk"))):
                for right in rights:
                    with self.subTest(stem=stem, left=left, right=right):
                        self.make_engine()
                        separate = self.stroke(stem, left + "-" + right)
                        asterisk = "*" if stem.endswith("*") else ""
                        left_stem, right_stem = stem.removesuffix("*").split("-")
                        attached = left_stem + left + "-" + right_stem + right + asterisk
                        self.make_engine()
                        self.assertEqual(self.stroke(attached), separate)

    def test_abstract_places_and_modifiers(self):
        for raw, expected in (("Knk-KAUt", "ここへ"), ("Knk-Tk", "ことへの"),
                              ("Nnk-Nnk", "なにか"), ("SK-TAU*", "あのところ"),
                              ("K-STN*", "この")):
            with self.subTest(stroke=raw):
                self.make_engine()
                self.assertEqual(self.stroke(raw), expected)
        for raw in ("K-NA", "S-NA", "TN-NA", "Y-STN*"):
            with self.subTest(stroke=raw):
                self.make_engine()
                before = self.stroke(raw)
                self.assertEqual(self.stroke("k-k"), before + "のが")

    def test_he_ka_after_other_particles(self):
        for raw in ("k-", "nt-", "-tk", "ST-", "TN-ST", "TN-K", "t-", "-t", "-k", "tk-k", "k-k"):
            for chord, suffix in (("nk-t", "へ"), ("nk-nk", "か"), ("ntk-", "な")):
                with self.subTest(raw=raw, chord=chord):
                    self.make_engine()
                    before = self.stroke(raw)
                    self.assertEqual(self.stroke(chord), before + suffix)


    def test_he_ka_boundaries(self):
        for raw in ("-nt", "-nk", "n-", "-n", "n-n", "-A"):
            with self.subTest(stroke=raw):
                self.make_engine()
                before = self.stroke("n-*", raw)
                self.assertEqual(self.stroke("nk-t"), before + "へ")
        self.make_engine()
        self.assertEqual(self.stroke("n-*", "#nk-nk", "nk-t"), "しているか、へ")

    def test_he_ka_undo_and_cross_particle_context(self):
        self.assertEqual(self.stroke("K-T", "K-KAU", "-U", "nk-nk"), "ことか")
        self.make_engine()
        self.assertEqual(self.stroke("n-*", "nk-nk", "-U", "k-k"), "しているのが")
        self.make_engine()
        self.assertEqual(self.stroke("K-KAU", "k-k", "-U", "nk-t"), "ここへ")


    def test_he_ka_typing_and_repeater(self):
        for mode in (0, 1):
            self.make_engine()
            self.module.is_typing_mode = True
            self.module.typing_mode = mode
            self.assertEqual(self.stroke("n-*", "#nk-nk"), kana_to_typing_output("しているか、", mode))
        self.module.is_typing_mode = False
        self.make_engine()
        self.assertEqual(self.stroke("n-*", "nk-nk", "#-", "#-"), "しているかかか")
        self.make_engine()
        self.assertEqual(self.stroke("K-KAU", "nk-t", "#-", "#-"), "ここへへへ")


    def test_he_ka_override_and_lookup_safety(self):
        override = StenoDictionary()
        override[("n-*",)] = "{^している^}"
        self.make_engine(override)
        self.assertEqual(self.stroke("n-*", "nk-t"), "しているへ")
        override[("n-*", Stroke("nk-t").rtfcre)] = "{^登録語^}"
        self.make_engine(override)
        self.assertEqual(self.stroke("n-*", "nk-t"), "登録語")
        self.make_engine()
        self.stroke("n-*")
        with contextlib.redirect_stdout(io.StringIO()):
            for raw in ("K-T", "ntk-", "K-KAU", "ntk-k", "k-k"):
                self.dictionary.get((raw,))
        self.assertEqual(self.stroke("nk-nk"), "しているか")

    def test_he_ka_same_batch(self):
        for raw, expected in (("n-*", "しているか"), ("K-KAU", "ここへ")):
            with self.subTest(stroke=raw):
                self.make_engine()
                with contextlib.redirect_stdout(io.StringIO()):
                    translations = [Translation([Stroke(s)], self.dictionary.get((s,)))
                                    for s in (raw, "nk-t" if expected.endswith("へ") else "nk-nk")]
                self.adapter.format([], translations, [])
                self.assertEqual(self.output.text, expected)


if __name__ == "__main__":
    unittest.main()
