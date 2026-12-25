"""ROS 2 (`ros2`): nodes, topics, launch files.

License: Apache-2.0 (ROS 2 is Apache-2.0).
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared"))
import taricha_cli as cli  # noqa: E402


def list_nodes() -> dict:
    """The nodes that are running."""
    return cli.run(["ros2", "node", "list"], timeout=30)


def get_topic_info() -> dict:
    """The topics and their types."""
    return cli.run(["ros2", "topic", "list", "-t"], timeout=30)


def run_launch(launch_file: str) -> dict:
    """Run a launch file."""
    return cli.run(["ros2", "launch", str(cli.here(launch_file))])


if __name__ == "__main__":
    cli.main(list_nodes, get_topic_info, run_launch)
