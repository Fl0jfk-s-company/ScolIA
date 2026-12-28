package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

/**
 * « Mes punitions » (socle 13, D2) : suivre ce que j'ai donné et marquer « faite » ; la vie scolaire voit aussi les retenues
 * manquées ou jamais planifiées. Le serveur juge qui peut marquer. Replanifier, lever, annuler : web.
 * Sources : `ent-db/src/discipline_d2.rs`. Miroir : `MesPunitions.swift`.
 */
object MesPunitions {
    val MODULE = Module("MES_PUNITIONS", "Mes punitions", 235, "valide")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && (c.a("punitions.donner") || voitASuivre(c.droits))
    }

    fun voitASuivre(droits: List<Droit>) =
        droits.any { it.action == "discipline.retenues.gerer" && it.portee == ContexteModule.PORTEE_ETABLISSEMENT }

    /** États depuis lesquels le serveur accepte « faite » (`EtatPunition`). */
    fun peutMarquerFaite(etat: String) = etat == "donnee" || etat == "planifiee" || etat == "non_effectuee"

    fun libelleEtat(etat: String) = when (etat) {
        "donnee" -> "À faire"
        "planifiee" -> "Retenue prévue"
        "effectuee" -> "Faite"
        "non_effectuee" -> "Non faite"
        "annulee" -> "Annulée"
        "levee" -> "Levée"
        else -> etat
    }

    /** À faire d'abord (les non faites en tête), puis le reste dans l'ordre du serveur. */
    fun trier(liste: List<PunitionMienne>): List<PunitionMienne> =
        liste.sortedBy { if (it.etat == "non_effectuee") 0 else if (peutMarquerFaite(it.etat)) 1 else 2 }

    const val MESSAGE_COUPURE = "Pas de réseau : rien n'a été changé."
}

@Serializable
data class PunitionMienne(
    val id: String,
    @SerialName("eleve_nom") val eleveNom: String,
    @SerialName("type_libelle") val typeLibelle: String,
    val etat: String,
    @SerialName("motif_famille") val motifFamille: String? = null,
    val travail: String? = null,
    val echeance: String? = null,
    @SerialName("donnee_le") val donneeLe: String,
    @SerialName("seance_debut") val seanceDebut: String? = null,
    @SerialName("seance_lieu") val seanceLieu: String? = null,
)

@Serializable
data class PunitionASuivre(
    @SerialName("punition_id") val punitionId: String,
    @SerialName("eleve_nom") val eleveNom: String,
    val nature: String,
    val etat: String,
    @SerialName("donnee_le") val donneeLe: String,
    @SerialName("derniere_presence") val dernierePresence: String? = null,
)

suspend fun ApiClient.mesPunitions(): List<PunitionMienne> =
    get("/discipline/punitions/miennes", ListSerializer(PunitionMienne.serializer()))

suspend fun ApiClient.punitionsASuivre(): List<PunitionASuivre> =
    get("/discipline/punitions/a-suivre", ListSerializer(PunitionASuivre.serializer()))

suspend fun ApiClient.marquerPunitionFaite(id: String, cle: String? = null) =
    envoyerSansReponse("POST", "/discipline/punitions/${ApiClient.seg(id)}/effectuee", null, cle)
