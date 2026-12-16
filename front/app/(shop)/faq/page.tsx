import { StoreClosed } from "@/components/shop/store-closed";
import { fetchFaqs, fetchStore } from "@/lib/shop/server";
import { isStoreOpen } from "@/lib/shop/store-config";
import { FaqAccordion } from "@/components/shop/faq-accordion";

export const metadata = { title: "Preguntas frecuentes" };
export const revalidate = 300;

export default async function FaqPage() {
  if (!isStoreOpen(await fetchStore())) return <StoreClosed />;
  const faqs = await fetchFaqs();
  return (
    <div className="cont" style={{ maxWidth: 840 }}>
      <div className="pg-t">
        <p className="caps" style={{ marginBottom: 12, marginTop: 0 }}>
          Ayuda
        </p>
        <h1>Preguntas frecuentes</h1>
        <p>Respuestas a las consultas más comunes sobre envíos, pagos y devoluciones.</p>
      </div>
      {faqs.length === 0 ? (
        <div className="vacio">
          <h2>Todavía no hay preguntas publicadas</h2>
        </div>
      ) : (
        <FaqAccordion items={faqs} />
      )}
    </div>
  );
}
