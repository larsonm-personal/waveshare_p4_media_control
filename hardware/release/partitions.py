"""Read ESP-IDF partition tables for board packages and vendor diagnostics."""

import os
import sys
from pathlib import Path


def partition_tool():
    if not os.environ.get("IDF_PATH"):
        raise ValueError("Activate ESP-IDF to read the partition table")
    tools = str(Path(os.environ["IDF_PATH"]) / "components/partition_table")
    if tools not in sys.path:
        sys.path.insert(0, tools)
    import gen_esp32part

    return gen_esp32part


def checked_partitions(data, offset):
    tool = partition_tool()
    try:
        partitions = tool.PartitionTable.from_binary(data)
        partitions.verify()
        partitions.verify_size_fits(32 * 1024 * 1024)
        if partitions.to_binary() != data:
            raise ValueError("Unexpected partition table contents")
    except tool.InputError as error:
        raise ValueError("Damaged partition table") from error

    # The SDK parser defaults to offset zero when used outside its CLI.
    if offset % tool.PARTITION_TABLE_SIZE or any(
        p.offset < offset + tool.PARTITION_TABLE_SIZE for p in partitions
    ):
        raise ValueError("Misaligned or overlapping partition table")
    if any(p.get_flags_list() for p in partitions):
        raise ValueError("Unexpected partition flags")
    return partitions
