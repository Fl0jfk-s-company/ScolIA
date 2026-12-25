package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Porte-monnaie de cantine (socle 25, lot P9) ----------
// Sources : `ent-types/src/paiements_porte_monnaie.rs` (`MonPorteMonnaieDto`, `MouvementDto`), `ent-api/src/paiements_porte_monnaie.rs`
// (`GET /paiements/mon-porte-monnaie`). Un élève ne reçoit que son solde (R-P24, CF-72) : `mouvements` est alors vide ; la famille reçoit
// solde et derniers mouvements des enfants dont elle est payeuse. **Un solde bas ou négatif n'est jamais un blocage** : le repas est
// servi (R-F20), l'écran n'affiche qu'une alerte. Recharges, annulations et prix du repas restent au guichet, sur le web (D-003).

@Serializable
data class MouvementPm(
    val id: String,
    val numero: String = "",
    /** `recharge`, `debit` ou `contre_passation`. */
    val nature: String,
    @SerialName("montant_centimes") val montantCentimes: Long,
    val jour: String = "",
    val moyen: String? = null,
    val annule: Boolean = false,
    @SerialName("solde_apres_centimes") val soldeApresCentimes: Long = 0,
)

@Serializable
data class MonPorteMonnaie(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_libelle") val eleveLibelle: String = "",
    @SerialName("solde_centimes") val soldeCentimes: Long,
    /** `ok`, `bas` ou `sous_plancher`. */
    val etat: String = "ok",
    val mouvements: List<MouvementPm> = emptyList(),
)

/** Porte-monnaie de cantine : élèves et familles. */
val MODULE_PORTE_MONNAIE = Module("PORTE_MONNAIE", "Porte-monnaie cantine", 107, "valide")

val declarationPorteMonnaie = declarer(MODULE_PORTE_MONNAIE) { it.profil == Profil.FAMILLE || it.profil == Profil.ELEVE }

/** Logique d'écran pure (testée hors Android). Le serveur reste la référence pour toute règle. */
object PorteMonnaie {
    fun libelleEtat(etat: String) = when (etat) {
        "bas" -> "Solde bas : pensez à recharger"
        "sous_plancher" -> "Solde négatif : à régulariser (le repas reste servi)"
        else -> "Solde suffisant"
    }

    /** Une alerte (jamais une erreur bloquante) dès que le solde n'est plus « ok ». */
    fun enAlerte(p: MonPorteMonnaie) = p.etat == "bas" || p.etat == "sous_plancher"

    fun libelleMouvement(m: MouvementPm): String {
        val base = when (m.nature) {
            "recharge" -> when (m.moyen) {
                "especes" -> "Recharge (espèces)"
                "cheque" -> "Recharge (chèque)"
                "virement" -> "Recharge (virement)"
                "cb" -> "Recharge (carte)"
                else -> "Recharge"
            }
            "debit" -> "Repas"
            "contre_passation" -> "Annulation"
            else -> "Mouvement"
        }
        return if (m.annule) "$base (annulée)" else base
    }

    fun ligne(m: MouvementPm) = "${Recus.date(m.jour)} · ${libelleMouvement(m)} · ${Recus.euros(m.montantCentimes)} · solde ${Recus.euros(m.soldeApresCentimes)}"

    /** Les enfants à solde bas ou négatif d'abord, puis par prénom : ce que la famille doit voir en premier. */
    fun ordonnes(l: List<MonPorteMonnaie>) = l.sortedWith(compareByDescending<MonPorteMonnaie> { enAlerte(it) }.thenBy { it.eleveLibelle })
}

suspend fun ApiClient.monPorteMonnaie(): List<MonPorteMonnaie> =
    get("/paiements/mon-porte-monnaie", ListSerializer(MonPorteMonnaie.serializer()))
