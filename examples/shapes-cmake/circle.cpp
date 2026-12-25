#include "shapes.h"

struct Circle : Shape {
  double r;
  explicit Circle(double radius) : r(radius) {}
  std::string name() const override { return "circle"; }
  double area() const override { return 3.14159265358979 * r * r; }
};
std::unique_ptr<Shape> circle(double radius) { return std::make_unique<Circle>(radius); }
