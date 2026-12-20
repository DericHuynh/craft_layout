#![allow(dead_code,elided_lifetimes_in_paths)]
trait Ret{ type Value; }
impl<'s,T> Ret for fn(&'s())->T {type Value=T;}
type Scoped<F>=<F as Ret>::Value;
struct Child<'s,T>(&'s T);
type Alias<'s,T>=Child<'s,T>;
struct Repr<F>{ child:F }
type Parent<'s,T>=Repr<Scoped<fn(&'s())->Alias<T>>>;
trait Same<T> {fn into_same(self)->T; fn as_same(&self)->&T; fn from_same(v:T)->Self;}
impl<T> Same<T> for T {fn into_same(self)->T{self} fn as_same(&self)->&T{self} fn from_same(v:T)->Self{v}}
impl<F> Repr<F> {
    fn get<'s,T:'s>(&self) -> &'s T where F: Same<Scoped<fn(&'s())->Alias<T>>> {
        self.child.as_same().0
    }
    fn get_owned<'s,T:'s>(self) -> &'s T where F: Same<Scoped<fn(&'s())->Alias<T>>> {
        self.child.into_same().0
    }
    // A static factory can specialize the return type but cannot constrain F
    // from the returned value alone without changing the receiver.
    fn make<'s,T:'s>(x:&'s T)->Self where F: Same<Scoped<fn(&'s())->Alias<T>>> {Self{child:F::from_same(Child(x))}}
}
fn main(){let x:Parent<u32>=Parent{child:Child(&42)};
assert_eq!(*x.get(),42); assert_eq!(*x.get_owned(),42);
let x=Parent::make(&42u32);assert_eq!(*x.get(),42);
}
