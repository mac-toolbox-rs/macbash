#include "shapes.h"
#include <stdexcept>

struct Square : Shape {
  double a;
  explicit Square(double side) : a(side) {}
  std::string name() const override { return "square"; }
  double area() const override { return a * a; }
};
std::unique_ptr<Shape> square(double side) {
  if (side < 0) throw std::invalid_argument("a side is negative");
  return std::make_unique<Square>(side);
}
