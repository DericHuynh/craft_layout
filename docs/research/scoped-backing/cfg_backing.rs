#![allow(dead_code,elided_lifetimes_in_paths)]
trait Ret {type Value;}
impl<'s,T> Ret for fn(&'s())->T {type Value=T;}
type Scoped<F>=<F as Ret>::Value;
struct Child<'s>(&'s str);
#[cfg(feature="extra")] struct Extra<'s>(&'s str);
// A generated token collector invokes only the active branch. Unlike generic
// argument attributes, the cfg attributes on macro invocation items are stable.
macro_rules! emit {
    ([$($generic:ident),*] [$($arg:ty),*] [$($field:tt)*]) => {
        struct Repr<$($generic),*> { $($field)* }
        type Parent<'s> = Repr<$($arg),*>;
    };
}
macro_rules! collect_extra {
    ([$($generic:ident),*] [$($arg:ty),*] [$($field:tt)*]) => {
        #[cfg(feature="extra")]
        emit!([$($generic,)* E] [$($arg,)* Scoped<fn(&'s())->Extra>] [$($field)* extra:E,]);
        #[cfg(not(feature="extra"))]
        emit!([$($generic),*] [$($arg),*] [$($field)*]);
    };
}
collect_extra!([C] [Scoped<fn(&'s())->Child>] [child:C,]);
fn narrow<'a:'b,'b>(p:Parent<'a>)->Parent<'b>{p}
fn main(){let p=Parent{child:Child("x"),#[cfg(feature="extra")] extra:Extra("y")};assert_eq!(narrow(p).child.0,"x");}
