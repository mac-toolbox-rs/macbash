#include "shapes.h"
#include <iostream>
#include <vector>

int main() {
  std::vector<std::unique_ptr<Shape>> all;
  all.push_back(circle(2));
  all.push_back(square(3));
  for (const auto &s : all) std::cout << s->name() << ": " << s->area() << "\n";
  try { square(-1); } catch (const std::exception &e) { std::cout << "refused: " << e.what() << "\n"; }
}
