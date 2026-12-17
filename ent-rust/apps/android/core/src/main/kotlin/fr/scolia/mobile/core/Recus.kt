package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Reçus et quittances de la famille (socle 25, lot P1d) ----------
// Sources : `ent-types/src/paiements_reglement.rs` (`RecuDto`, `LigneRecuDto`), `ent-api/src/paiements_reglement.rs`
// (`GET /paiements/mes-recus`). La famille lit les reçus, quittances et pièces d'annulation des **seuls** comptes dont elle est
// payeuse (le serveur filtre : un autre payeur du même élève ne voit pas les siens). L'encaissement, l'annulation et les
// chèques en série restent au guichet, sur le web (D-003). Aucun IBAN ni donnée bancaire dans ces données.

@Serializable
data class LigneRecu(
    val rang: Int = 0,
    @SerialName("facture_id") val factureId: String = "",
    @SerialName("facture_numero") val factureNumero: String = "",
    @SerialName("montant_centimes") val montantCentimes: Long = 0,
    @SerialName("reste_apres_centimes") val resteApresCentimes: Long = 0,
)

/** Un reçu, une quittance ou une pièce d'annulation, tel que stocké. `conforme` : l'empreinte recalculée est celle qui a été scellée. */
@Serializable
data class RecuFamille(
    val id: String,
    val numero: String,
    /** `recu`, `quittance` ou `annulation`. */
    val nature: String,
    @SerialName("foyer_id") val foyerId: String = "",
    @SerialName("reglement_id") val reglementId: String = "",
    @SerialName("facture_id") val factureId: String? = null,
    @SerialName("montant_centimes") val montantCentimes: Long,
    val moyen: String = "",
    @SerialName("date_effet") val dateEffet: String = "",
    @SerialName("payeur_libelle") val payeurLibelle: String? = null,
    val reference: String? = null,
    @SerialName("recu_annule_id") val recuAnnuleId: String? = null,
    val empreinte: String = "",
    @SerialName("emis_le") val emisLe: String = "",
    val lignes: List<LigneRecu> = emptyList(),
    val conforme: Boolean = true,
)

/** Reçus et quittances des paiements reçus sur les comptes de la famille. Famille seulement. */
val MODULE_MES_RECUS = Module("MES_RECUS", "Mes reçus", 108, "valide")

val declarationRecus = declarer(MODULE_MES_RECUS) { it.profil == Profil.FAMILLE }

/** Logique d'écran pure (testée hors Android). Le serveur reste la référence pour toute règle. */
object Recus {
    /** `123456` → `1 234,56 €` (espace fine insécable pour les milliers, espace insécable avant le symbole). */
    fun euros(centimes: Long): String {
        val signe = if (centimes < 0) "-" else ""
        val abs = Math.abs(centimes)
        val entiers = (abs / 100).toString()
        val groupes = StringBuilder()
        entiers.forEachIndexed { i, c ->
            if (i > 0 && (entiers.length - i) % 3 == 0) groupes.append(' ')
            groupes.append(c)
        }
        return "$signe$groupes,${(abs % 100).toString().padStart(2, '0')} €"
    }

    fun libelleNature(nature: String) = when (nature) {
        "recu" -> "Reçu"
        "quittance" -> "Quittance"
        "annulation" -> "Pièce d'annulation"
        else -> "Pièce"
    }

    fun libelleMoyen(moyen: String) = when (moyen) {
        "especes" -> "Espèces"
        "cheque" -> "Chèque"
        "virement" -> "Virement"
        "cb" -> "Carte"
        else -> "Autre"
    }

    /** `2026-09-01` → `01/09/2026` ; brut si illisible. */
    fun date(iso: String): String {
        val p = iso.take(10).split('-')
        return if (p.size == 3 && p.all { it.isNotEmpty() && it.all(Char::isDigit) }) "${p[2]}/${p[1]}/${p[0]}" else iso
    }

    /** Titre d'une carte : `Quittance Q000012 · 80,00 €`. */
    fun titre(r: RecuFamille) = "${libelleNature(r.nature)} ${r.numero} · ${euros(r.montantCentimes)}"

    fun sousTitre(r: RecuFamille): String {
        val t = StringBuilder("${libelleMoyen(r.moyen)} · ${date(r.dateEffet)}")
        r.payeurLibelle?.takeIf { it.isNotBlank() }?.let { t.append(" · payé par ").append(it) }
        return t.toString()
    }

    fun libelleLigne(l: LigneRecu) = "${l.factureNumero} : ${euros(l.montantCentimes)} · reste dû ${euros(l.resteApresCentimes)}"

    /** Les pièces les plus récentes d'abord ; un reçu annulé garde sa pièce d'annulation à côté, jamais effacé. */
    fun ordonnes(l: List<RecuFamille>) = l.sortedWith(compareByDescending<RecuFamille> { it.emisLe }.thenByDescending { it.numero })

    fun alerteConformite(r: RecuFamille) = if (r.conforme) null else "Le contenu de cette pièce ne correspond plus à son empreinte : signalez-le à l'établissement."
}

suspend fun ApiClient.mesRecus(): List<RecuFamille> =
    get("/paiements/mes-recus", ListSerializer(RecuFamille.serializer()))
