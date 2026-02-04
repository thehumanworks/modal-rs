from __future__ import annotations

import inspect
import re
import shlex
import sys
from typing import Iterable, Sequence

import fire

_SINGLE_CHAR_FLAG_RE = re.compile(r"^-[A-Za-z]($|=)")
_NEGATIVE_NUMBER_RE = re.compile(r"^-\d")


def _split_flag_args(args: Sequence[str]) -> tuple[list[str], list[str]]:
    if "--" not in args:
        return list(args), []
    separator_index = len(args) - 1 - list(reversed(args)).index("--")
    return list(args[:separator_index]), list(args[separator_index + 1 :])


def _normalize_flag_key(key: str) -> str:
    if key.startswith("no-"):
        key = "no" + key[3:]
    return key.replace("-", "_")


def _is_negative_number(argument: str) -> bool:
    return bool(_NEGATIVE_NUMBER_RE.match(argument))


def _is_single_char_flag(argument: str) -> bool:
    return bool(_SINGLE_CHAR_FLAG_RE.match(argument))


def _resolve_target(component: object, args: Sequence[str]) -> object:
    current = component
    remaining = list(args)
    while remaining:
        token = remaining[0]
        if token.startswith("-"):
            break
        if isinstance(current, dict):
            if token in current:
                current = current[token]
                remaining.pop(0)
                continue
            break
        if hasattr(current, token):
            current = getattr(current, token)
            remaining.pop(0)
            continue
        break
    return current


def _get_param_info(target: object) -> tuple[list[inspect.Parameter], set[str]]:
    if not callable(target):
        return [], set()
    try:
        signature = inspect.signature(target)
    except (TypeError, ValueError):
        return [], set()

    params: list[inspect.Parameter] = []
    bool_params: set[str] = set()

    for name, param in signature.parameters.items():
        if name in {"self", "cls"}:
            continue
        if param.kind not in (
            inspect.Parameter.POSITIONAL_ONLY,
            inspect.Parameter.POSITIONAL_OR_KEYWORD,
            inspect.Parameter.KEYWORD_ONLY,
        ):
            continue
        params.append(param)
        if isinstance(param.default, bool):
            bool_params.add(name)
        elif param.annotation is bool:
            bool_params.add(name)

    return params, bool_params


def _build_short_flag_map(params: Iterable[inspect.Parameter]) -> dict[str, str]:
    params = list(params)
    counts: dict[str, int] = {}
    for param in params:
        if param.name:
            counts[param.name[0]] = counts.get(param.name[0], 0) + 1

    short_flags: dict[str, str] = {}
    for param in params:
        if not param.name:
            continue
        first_letter = param.name[0]
        if len(param.name) == 1:
            short_flags[first_letter] = param.name
        elif counts.get(first_letter, 0) == 1 and first_letter not in short_flags:
            short_flags[first_letter] = param.name

    return short_flags


def _normalize_long_flag(argument: str, bool_params: set[str]) -> list[str]:
    stripped = argument[2:]
    if "=" in stripped:
        key, value = stripped.split("=", 1)
    else:
        key, value = stripped, None

    key = _normalize_flag_key(key)

    if key.startswith("no") and key[2:] in bool_params:
        param = key[2:]
        if value is None:
            return [f"--{param}", "False"]
        return [f"--{param}", value]

    if value is None:
        if key in bool_params:
            return [f"--{key}", "True"]
        return [f"--{key}"]

    return [f"--{key}", value]


def _normalize_short_flag(
    argument: str, short_flags: dict[str, str], bool_params: set[str]
) -> list[str] | None:
    if "=" in argument:
        key, value = argument[1:].split("=", 1)
    else:
        key, value = argument[1:], None

    if len(key) != 1:
        return None

    if key not in short_flags:
        return None

    param = short_flags[key]
    normalized = [f"--{param}"]
    if value is not None:
        normalized.append(value)
    elif param in bool_params:
        normalized.append("True")
    return normalized


def normalize_fire_args(component: object, args: Sequence[str]) -> list[str]:
    fire_args, flag_args = _split_flag_args(args)
    target = _resolve_target(component, fire_args)
    params, bool_params = _get_param_info(target)
    short_flags = _build_short_flag_map(params)

    normalized: list[str] = []
    index = 0
    while index < len(fire_args):
        argument = fire_args[index]

        if _is_negative_number(argument):
            normalized.append(argument)
            index += 1
            continue

        if argument.startswith("--") and len(argument) > 2:
            normalized.extend(_normalize_long_flag(argument, bool_params))
            index += 1
            continue

        if _is_single_char_flag(argument):
            converted = _normalize_short_flag(argument, short_flags, bool_params)
            if converted is not None:
                normalized.extend(converted)
                index += 1
                continue

        normalized.append(argument)
        index += 1

    if flag_args:
        normalized.append("--")
        normalized.extend(flag_args)

    return normalized


def Fire(component=None, command=None, name=None, serialize=None):
    if command is None:
        args = sys.argv[1:]
    elif isinstance(command, str):
        args = shlex.split(command)
    else:
        args = list(command)

    normalized_args = normalize_fire_args(component, args)
    return fire.Fire(
        component,
        command=normalized_args,
        name=name,
        serialize=serialize,
    )
