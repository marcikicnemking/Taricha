# Starts two ROS 2 nodes that talk to each other. Needs the package demo_nodes_cpp.

from launch import LaunchDescription
from launch_ros.actions import Node


def generate_launch_description():
    return LaunchDescription([
        Node(package="demo_nodes_cpp", executable="talker", output="screen"),
        Node(package="demo_nodes_cpp", executable="listener", output="screen"),
    ])
