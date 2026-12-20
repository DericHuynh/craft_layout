#![allow(dead_code,elided_lifetimes_in_paths)]
trait Ret{type Value;}
impl<'s,T> Ret for fn(&'s())->T{type Value=T;}
type Scoped<F>=<F as Ret>::Value;
struct Child<'s>(&'s str);
trait Kind{type Output<'s>;}
struct A;struct B;
impl Kind for A{type Output<'s>=Child<'s>;}
impl Kind for B{type Output<'s>=Child<'s>;}
type Alias<'s,T>=<T as Kind>::Output<'s>;
struct Repr<F>{child:F}
type Parent<'s,T>=Repr<Scoped<fn(&'s())->Alias<T>>>;
fn swap<'s>(x:Parent<'s,A>)->Parent<'s,B>{x}
fn main(){let x:Parent<A>=Parent::<A>{child:Child("same")};let y:Parent<B>=swap(x);assert_eq!(y.child.0,"same");}
