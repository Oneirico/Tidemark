use std::time::Duration;

use super::*;
use crate::lang::{pack_of, parse};

/// Each class of `text` as `name kind methods@row`.
fn read(path: &str, text: &str) -> Vec<String> {
    let pack = pack_of(path).unwrap();
    let parsed = parse(pack, path, text, Duration::from_secs(5));
    assert!(parsed.issues.is_empty(), "{path}: {:?}", parsed.issues);
    classes_of(pack, &parsed.tree.unwrap(), text)
        .iter()
        .map(|c| format!("{} {} {}@{}", c.name, c.kind.as_str(), c.methods, c.span.start_line))
        .collect()
}

#[test]
fn python_reads_each_kind_from_the_decorators_and_bases() {
    let text = "\
@dataclass(frozen=True)
class Point:
    x: int
    def norm(self): return 0
    def scale(self, k): return self

class Row(NamedTuple):
    a: int

class Color(enum.Enum):
    RED = 1

class Reader(Protocol):
    def read(self) -> bytes: ...

class Base(metaclass=ABCMeta):
    pass

class NotFound(LookupError):
    pass

class Gone(NotFound):
    pass

class FooError:
    def message(self): return ''

class Elsewhere(errors.AppError):
    pass

class Outer:
    def a(self): pass
    class Inner:
        def b(self): pass
        def c(self): pass
    def d(self):
        def helper(): pass
";
    assert_eq!(
        read("a.py", text),
        [
            "Point record 2@1",
            "Row record 0@6",
            "Color enum 0@9",
            "Reader interface 1@12",
            "Base interface 0@15",
            "NotFound exception 0@18",
            "Gone exception 0@21",
            "FooError class 1@24",
            "Elsewhere class 0@27",
            "Outer class 2@30",
            "Inner class 2@32",
        ]
    );
}

#[test]
fn typescript_reads_each_kind_and_a_shape_with_a_method_is_an_interface() {
    let text = "\
interface Point { x: number; y: number }
type Size = { w: number; onResize: () => void };
interface Store { name: string; get(k: string): string; put?(k: string): void }
enum Mode { A, B }
class HttpError extends Error { status() { return 1; } }
class NotFound extends HttpError {}
class FooError { message() { return ''; } }
class Remote extends errors.AppError {}
abstract class Shape { abstract area(): number; describe() { return ''; } }
const Anon = class { run() {} };
const store = { get() {} };
";
    assert_eq!(
        read("a.ts", text),
        [
            "Point record 0@0",
            "Size record 0@1",
            "Store interface 2@2",
            "Mode enum 0@3",
            "HttpError exception 1@4",
            "NotFound exception 0@5",
            "FooError class 1@6",
            "Remote class 0@7",
            "Shape class 2@8",
            "Anon class 1@9",
        ]
    );
}

#[test]
fn javascript_reads_its_classes_and_a_nested_class_keeps_its_own_methods() {
    let text = "\
class Bad extends TypeError {}
class Outer {
  a() {}
  b() {
    return class Inner { c() {} };
  }
}
";
    assert_eq!(read("a.js", text), ["Bad exception 0@0", "Outer class 2@1", "Inner class 1@4"]);
}

#[test]
fn rust_counts_the_methods_of_every_impl_and_a_traits_signatures() {
    let text = "\
struct Store { items: Vec<u8> }
impl Store { fn new() -> Self { Store { items: Vec::new() } } fn len(&self) -> usize { 0 } }
impl Default for Store { fn default() -> Self { Store::new() } }
enum Mode { A, B }
impl Mode { fn flip(self) -> Self { self } }
trait Reader { fn read(&self) -> u8; fn twice(&self) -> u8 { self.read() } }
struct Unit;
fn free() { let f = |x: u8| x; }
";
    assert_eq!(read("a.rs", text), ["Store class 3@0", "Mode enum 1@3", "Reader interface 2@5", "Unit record 0@6"]);
}

#[test]
fn a_rust_struct_with_an_inherent_method_is_a_class_and_trait_impls_alone_leave_a_record() {
    let text = "\
struct Bag { a: u8, b: u8 }
struct Shown { a: u8 }
impl std::fmt::Display for Shown { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { Ok(()) } }
impl From<u8> for Shown { fn from(a: u8) -> Self { Shown { a } } }
struct Store<T> { items: Vec<T> }
impl<T> Store<T> { fn len(&self) -> usize { 0 } }
struct Empty;
impl Empty { const N: u8 = 1; }
union Bits { i: u32, f: f32 }
impl Bits { fn raw(&self) -> u32 { 0 } }
";
    assert_eq!(
        read("a.rs", text),
        ["Bag record 0@0", "Shown record 2@1", "Store class 1@4", "Empty record 0@6", "Bits class 1@8"]
    );
}

#[test]
fn go_struct_without_a_receiver_stays_a_record() {
    assert_eq!(read("a.go", "package a\n\ntype Point struct{ x, y int }\n"), ["Point record 0@2"]);
}

#[test]
fn go_counts_pointer_and_value_receivers_and_an_interfaces_methods() {
    let text = "\
package a

type Store struct{ n int }

func (s *Store) Put(v int) { s.n = v }
func (s Store) Get() int { return s.n }
func (s *Store[K]) Len() int { return 0 }

type Reader interface {
	Read() int
	Close()
}

type ID int

func (i ID) String() string { return \"\" }
func free() {}
";
    assert_eq!(read("a.go", text), ["Store class 3@2", "Reader interface 2@8"]);
}

#[test]
fn julia_reads_structs_exceptions_abstract_types_and_enums() {
    let text = "\
struct Point
    x::Int
end
mutable struct Bad <: Exception
    msg::String
end
abstract type Shape end
struct Circle <: Shape
    r::Float64
end
abstract type AppError <: Exception end
struct Gone <: AppError end
struct FooError end
@enum Color red green
@enum Fruit::UInt8 apple
@show Point
area(c::Circle) = c.r
";
    assert_eq!(
        read("a.jl", text),
        [
            "Point record 0@0",
            "Bad exception 0@3",
            "Shape interface 0@6",
            "Circle record 0@7",
            "AppError exception 0@10",
            "Gone exception 0@11",
            "FooError record 0@12",
            "Color enum 0@13",
            "Fruit enum 0@14",
        ]
    );
}

#[test]
fn bash_has_no_classes() {
    assert!(read("a.sh", "f() { :; }\n").is_empty());
}
