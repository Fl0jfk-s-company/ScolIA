package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Plan de paiement » (socle 25, P6b) : la famille (payeur) demande un paiement en plusieurs mensualités, lit le texte exact du plan
// proposé, le signe (empreinte du texte lu) ou le refuse. Sources : `ent-types/src/paiements_plans.rs` (`PlanDto`, `EcheancePlanDto`,
// `DemanderPlanBody`, `SignerPlanBody`) ; routes `GET /paiements/mes-plans`, `POST /paiements/mes-plans/demande`,
// `POST /paiements/mes-plans/{id}/signature`, `POST /paiements/mes-plans/{id}/refus`. Le serveur décide de tout (payeur du foyer,
// montant, échéancier, statut). Jamais gardé hors ligne (données financières). Le suivi des mandats reste dans « Prélèvements ».

@Serializable
data class EcheancePlanApurement(
    val rang: Int,
    @SerialName("date_echeance") val dateEcheance: String,
    @SerialName("montant_centimes") val montantCentimes: Long,
    @SerialName("manquee_le") val manqueeLe: String? = null,
)

@Serializable
data class PlanApurement(
    val id: String,
    val numero: Long = 0,
    @SerialName("foyer_id") val foyerId: String,
    val foyer: String = "",
    /** `demande`, `propose`, `actif`, `revocation_proposee`, `termine`, `revoque`, `refuse`. */
    val statut: String,
    @SerialName("total_centimes") val totalCentimes: Long = 0,
    @SerialName("nb_echeances") val nbEcheances: Int = 0,
    val texte: String = "",
    @SerialName("texte_sha256") val texteSha256: String = "",
    @SerialName("signe_le") val signeLe: String? = null,
    val echeances: List<EcheancePlanApurement> = emptyList(),
)

@Serializable
data class DemandePlanSaisie(
    @SerialName("foyer_id") val foyerId: String,
    @SerialName("nb_echeances") val nbEcheances: Int,
    @SerialName("premiere_echeance") val premiereEcheance: String,
)

@Serializable
data class SignaturePlanSaisie(@SerialName("texte_sha256") val texteSha256: String)

object PlansPaiement {
    val MODULE = Module("PLANS_PAIEMENT", "Plan de paiement", 175, "valide")

    /** Les familles : le serveur vérifie que la personne est payeur du foyer. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    const val MENSUALITES_MIN = 2
    const val MENSUALITES_MAX = 36

    const val DEMANDEE = "Votre demande est transmise. Un plan vous sera proposé à lire et à signer."
    const val SIGNE = "Plan signé. Aucune relance tant que vous respectez les mensualités."
    const val REFUSE = "Plan refusé."
    const val AUCUN = "Aucun plan de paiement."
    const val MENTION_SIGNATURE = "En signant, vous reconnaissez devoir ces sommes aux dates indiquées. Signez seulement après lecture."
    const val MENTION_DEMANDE = "Vous avez du mal à régler en une fois ? Demandez un paiement en plusieurs mensualités : rien n'est engagé tant que vous n'avez pas signé."

    fun libelleStatut(statut: String): String = when (statut) {
        "demande" -> "Demande en cours d'examen"
        "propose" -> "Plan proposé : à lire, puis signer ou refuser"
        "actif", "revocation_proposee" -> "Plan en cours : aucune relance pendant qu'il est respecté"
        "termine" -> "Plan soldé"
        "revoque" -> "Plan terminé : contactez l'établissement"
        "refuse" -> "Plan refusé"
        else -> "Plan"
    }

    /** Seul un plan « proposé » se signe ou se refuse. */
    fun aSigner(p: PlanApurement): Boolean = p.statut == "propose"

    /** Plans à montrer : tous sauf les refusés et soldés, les plus récents (numéro) d'abord. */
    fun visibles(l: List<PlanApurement>): List<PlanApurement> =
        l.filter { it.statut != "refuse" && it.statut != "termine" }.sortedWith(compareByDescending<PlanApurement> { it.numero }.thenBy { it.id })

    fun nbValide(texte: String): Int? = texte.trim().toIntOrNull()?.takeIf { it in MENSUALITES_MIN..MENSUALITES_MAX }

    /** `AAAA-MM-JJ` réel (jour existant), sinon `null` ; le serveur juge le délai. */
    fun jourValide(texte: String): String? {
        val t = texte.trim()
        val m = Regex("""(\d{4})-(\d{2})-(\d{2})""").matchEntire(t) ?: return null
        val (a, mo, j) = m.destructured
        val mois = mo.toInt()
        val jours = when (mois) {
            1, 3, 5, 7, 8, 10, 12 -> 31
            4, 6, 9, 11 -> 30
            2 -> if (a.toInt() % 4 == 0 && (a.toInt() % 100 != 0 || a.toInt() % 400 == 0)) 29 else 28
            else -> return null
        }
        return t.takeIf { j.toInt() in 1..jours }
    }

    fun saisie(foyerId: String?, nb: String, premiere: String): DemandePlanSaisie? {
        val f = foyerId?.takeIf { it.isNotBlank() } ?: return null
        val n = nbValide(nb) ?: return null
        val j = jourValide(premiere) ?: return null
        return DemandePlanSaisie(f, n, j)
    }

    fun intention(verbe: String, cle: String): String = "plan-paiement-$verbe:$cle"
}

suspend fun ApiClient.mesPlansApurement(): List<PlanApurement> =
    get("/paiements/mes-plans", ListSerializer(PlanApurement.serializer()))

suspend fun ApiClient.demanderPlan(corps: DemandePlanSaisie, cle: String? = null): PlanApurement =
    post("/paiements/mes-plans/demande", json.encodeToString(DemandePlanSaisie.serializer(), corps), PlanApurement.serializer(), cle = cle)

/** Signe le texte exact lu : l'empreinte est celle que le serveur a envoyée avec le plan. */
suspend fun ApiClient.signerPlan(p: PlanApurement, cle: String? = null): PlanApurement =
    post(
        "/paiements/mes-plans/${ApiClient.seg(p.id)}/signature",
        json.encodeToString(SignaturePlanSaisie.serializer(), SignaturePlanSaisie(p.texteSha256)),
        PlanApurement.serializer(),
        cle = cle,
    )

suspend fun ApiClient.refuserPlan(id: String, cle: String? = null): PlanApurement =
    post("/paiements/mes-plans/${ApiClient.seg(id)}/refus", "{}", PlanApurement.serializer(), cle = cle)
