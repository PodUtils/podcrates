"""Count a single close when both directions cross the byte cap together."""
import asyncio
import importlib.util
from pathlib import Path
import unittest
from unittest.mock import AsyncMock, Mock, patch

spec = importlib.util.spec_from_file_location("relays", Path(__file__).with_name("relays.py"))
relays = importlib.util.module_from_spec(spec)
spec.loader.exec_module(relays)


def buffered(data):
    stream = asyncio.StreamReader()
    stream.feed_data(data)
    return stream


def writer():
    stream = Mock()
    stream.drain = AsyncMock()
    return stream


class Limits(unittest.IsolatedAsyncioTestCase):
    async def test_one_close_when_both_directions_reach_the_cap(self):
        with patch.object(relays, "port", return_value=0), patch("ssl.create_default_context"):
            road = relays.Road(Path(), 0)
        frame = bytes((0x82, 1, 0))
        request = buffered(b"GET /v1/connect/test HTTP/1.1\r\n\r\n" + frame * 33)
        reply = buffered(b"HTTP/1.1 101 Switching Protocols\r\n\r\n" + frame * 33)
        client = writer()
        with patch.object(relays, "MIB", 1), patch("asyncio.open_connection", return_value=(reply, writer())):
            await asyncio.wait_for(road.connect(request, client), 1)
        self.assertEqual(road.counts["bytes"], 1)
        closes = [data for (data,), _ in client.write.call_args_list if data.startswith(b"\x88")]
        self.assertEqual(len(closes), 1)


if __name__ == "__main__":
    unittest.main()
