// Expected failure (E0207): the compiler does not invert a projection.
#![allow(dead_code,elided_lifetimes_in_paths)]
trait Ret {type Value;}
impl<'s,T> Ret for fn(&'s())->T {type Value=T;}
type Scoped<F>=<F as Ret>::Value;
struct Child<'s,T>(&'s T);
type Alias<'s,T>=Child<'s,T>;
struct Repr<F>{child:F}
type Parent<'s,T>=Repr<Scoped<fn(&'s())->Alias<T>>>;
impl<'s,T> Parent<'s,T>{fn get(self)->&'s T{self.child.0}}
fn main(){}
