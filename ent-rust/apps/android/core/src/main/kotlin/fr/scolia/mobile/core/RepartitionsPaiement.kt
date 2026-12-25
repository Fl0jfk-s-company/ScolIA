package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Répartition de paiement » (socle 24, F1/F2, famille) : accepter ou refuser un changement de payeur qui attend la réponse du payeur
// désigné (R-F30). Sources : `ent-types/src/finances_comptes.rs` (`DesignationAAccepterDto`, `PartPayeurDto`, `ResultatDesignationDto`) ;
// routes `GET /finances/famille/designations-a-accepter`, `POST /finances/designations/{groupe}/accepter|refuser`. Le payeur ne voit que
// ses parts et le nombre d'autres payeurs (jamais leur identité) : le serveur cloisonne. Jamais gardé hors ligne. La demande d'une
// répartition et le dépôt d'une pièce restent sur le web.

@Serializable
data class PartPayeur(
    val libelle: String = "",
    @SerialName("part_bps") val partBps: Int,
    val rang: Int = 0,
)

@Serializable
data class DesignationAAccepter(
    @SerialName("groupe_id") val groupeId: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_prenom") val elevePrenom: String,
    val categorie: String,
    @SerialName("date_effet") val dateEffet: String,
    @SerialName("mes_parts") val mesParts: List<PartPayeur> = emptyList(),
    @SerialName("autres_payeurs") val autresPayeurs: Int = 0,
)

/** `statut` : `effective` ou `en_attente` (d'autres payeurs doivent encore répondre). */
@Serializable
data class ResultatDesignation(
    @SerialName("groupe_id") val groupeId: String,
    val statut: String,
    @SerialName("consequences_proposees") val consequencesProposees: Int = 0,
)

object RepartitionsPaiement {
    val MODULE = Module("REPARTITIONS_PAIEMENT", "Répartition de paiement", 174, "valide")

    /** Les familles : le serveur ne montre que ce qui concerne le payeur connecté. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    const val AUCUNE = "Aucun changement de payeur n'attend votre réponse."
    const val MENTION_WEB = "La demande d'une répartition et le dépôt d'une pièce (jugement, convention) se font sur le web."
    const val CONFIRMER_ACCEPTER = "Vous acceptez de payer la part indiquée. La répartition ne s'applique que lorsque tous les payeurs désignés l'ont acceptée."
    const val CONFIRMER_REFUSER = "Vous refusez cette répartition. Rien ne change pour l'instant et le secrétariat est prévenu : il pourra vous demander une pièce (jugement, convention) ou un accord."

    private val CATEGORIES = mapOf(
        "toutes" to "Toutes les catégories", "scolarite" to "Scolarité", "restauration" to "Restauration", "internat" to "Internat",
        "activite" to "Activités", "frais" to "Frais", "voyages" to "Voyages", "fournitures" to "Fournitures",
    )

    fun libelleCategorie(code: String): String = CATEGORIES[code] ?: code.replace('_', ' ')

    /** `33,33 %` (virgule française, sans zéro inutile) à partir de points de base. */
    fun pourcentage(bps: Int): String {
        val entier = bps / 100
        val reste = bps % 100
        return when {
            reste == 0 -> "$entier %"
            reste % 10 == 0 -> "$entier,${reste / 10} %"
            else -> "$entier,${reste.toString().padStart(2, '0')} %"
        }
    }

    fun phraseAutresPayeurs(n: Int): String = when (n) {
        0 -> "Vous êtes le seul payeur désigné."
        1 -> "1 autre payeur est désigné dans cette répartition."
        else -> "$n autres payeurs sont désignés dans cette répartition."
    }

    /** « 12/10/2026 » à partir de `AAAA-MM-JJ` ; un format inattendu est rendu tel quel. */
    fun dateFr(iso: String): String {
        val p = iso.split("-")
        return if (p.size == 3 && p[0].length == 4) "${p[2]}/${p[1]}/${p[0]}" else iso
    }

    fun titre(d: DesignationAAccepter): String = "${d.elevePrenom} · ${libelleCategorie(d.categorie)} à partir du ${dateFr(d.dateEffet)}"

    fun phraseReponse(accepte: Boolean, statut: String): String = when {
        !accepte -> "Répartition refusée : rien ne change, le secrétariat est prévenu."
        statut == "effective" -> "Répartition acceptée : tous les payeurs ont répondu, elle s'applique à la date d'effet."
        else -> "Répartition acceptée : elle s'appliquera quand les autres payeurs désignés l'auront acceptée."
    }

    /** Les plus proches de leur date d'effet d'abord ; ordre stable. */
    fun trier(l: List<DesignationAAccepter>): List<DesignationAAccepter> =
        l.sortedWith(compareBy<DesignationAAccepter> { it.dateEffet }.thenBy { it.elevePrenom }.thenBy { it.groupeId })

    fun intention(verbe: String, groupe: String): String = "repartition-$verbe:$groupe"
}

suspend fun ApiClient.designationsAAccepter(): List<DesignationAAccepter> =
    get("/finances/famille/designations-a-accepter", ListSerializer(DesignationAAccepter.serializer()))

suspend fun ApiClient.accepterDesignation(groupe: String, cle: String? = null): ResultatDesignation =
    post("/finances/designations/${ApiClient.seg(groupe)}/accepter", "{}", ResultatDesignation.serializer(), cle = cle)

suspend fun ApiClient.refuserDesignation(groupe: String, cle: String? = null): ResultatDesignation =
    post("/finances/designations/${ApiClient.seg(groupe)}/refuser", "{}", ResultatDesignation.serializer(), cle = cle)
