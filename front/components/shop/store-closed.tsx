import Link from "next/link";
import { Scene } from "@/components/shop/scene";

export function StoreClosed() {
  return (
    <section className="apagada">
      <div className="apagada-txt">
        <p className="apagada-marca">
          <b>Cinnamon</b>
          <small>Make up &amp; accesorios</small>
        </p>
        <span className="apagada-linea" aria-hidden="true" />
        <h1>Tienda por el momento no disponible</h1>
        <Link className="btn" href="/orders">
          Ver mis pedidos
        </Link>
      </div>
      <div className="apagada-img">
        <Scene image="scene:apagada" alt="Trazo de labial" />
      </div>
    </section>
  );
}
