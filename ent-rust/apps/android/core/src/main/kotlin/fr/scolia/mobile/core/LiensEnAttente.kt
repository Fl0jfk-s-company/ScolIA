package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Mes liens à confirmer (socle 2, lot A0 ; famille) ----------
// Sources : `ent-api/src/dossier.rs` (`GET /dossier/mes-liens-en-attente`, `POST …/{id}/reponse`), `ent-types/src/dossier.rs`
// (`MonLienEnAttenteDto`, `ReponseLienBody`), web `modules/liens_en_attente/modele.rs` (libellés repris à l'identique). La personne
// que l'établissement a déclarée responsable d'un élève (invitation, secrétariat, inscription) confirme ou refuse : aucun accès n'est
// ouvert avant sa réponse. Le serveur est seul juge (le lien doit être le sien) ; l'appli ne montre que le prénom et l'initiale du nom
// de l'élève, comme le serveur les rend. Jamais en cache hors ligne.

@Serializable
data class LienEnAttente(
    val id: String,
    @SerialName("eleve_prenom") val elevePrenom: String = "",
    @SerialName("eleve_initiale") val eleveInitiale: String = "",
    val lien: String = "",
    @SerialName("demande_le") val demandeLe: String = "",
)

@Serializable
data class ReponseLienCorps(val accepter: Boolean)

object LiensEnAttente {
    val MODULE = Module("LIENS_EN_ATTENTE", "Mes liens à confirmer", 153, "valide")

    /** Famille seulement ; le serveur ne rend que les liens de la personne connectée. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    const val FAMILLE_INTENTION = "lien-en-attente:"
    const val AUCUN = "Aucune confirmation en attente."
    const val INTRO = "L'établissement vous a déclaré(e) responsable d'un élève. Vérifiez et répondez : aucun accès n'est ouvert avant votre réponse."
    const val REFUS = "Ce lien ne peut pas être traité ici. Adressez-vous au secrétariat de l'établissement."

    /** « Vous êtes déclaré(e) responsable de Léa M. (mère) » ; dégradé sans prénom ni lien. */
    fun libelle(l: LienEnAttente): String {
        val prenom = l.elevePrenom.trim()
        val initiale = l.eleveInitiale.trim().trimEnd('.').trim()
        var eleve = prenom
        if (initiale.isNotEmpty()) {
            if (eleve.isNotEmpty()) eleve += " "
            eleve += initiale.uppercase() + "."
        }
        if (eleve.isEmpty()) eleve = "un élève"
        val nature = l.lien.trim()
        return if (nature.isEmpty()) "Vous êtes déclaré(e) responsable de $eleve" else "Vous êtes déclaré(e) responsable de $eleve ($nature)"
    }

    /** Libellé accessible d'un bouton, qui rappelle l'élève concerné. */
    fun libelleBouton(action: String, l: LienEnAttente) = "$action : ${libelle(l)}"

    /** Les demandes les plus anciennes d'abord, puis le prénom. */
    fun trier(l: List<LienEnAttente>): List<LienEnAttente> =
        l.sortedWith(compareBy<LienEnAttente> { it.demandeLe }.thenBy { it.elevePrenom }.thenBy { it.id })

    fun messageIssue(accepter: Boolean) =
        if (accepter) "Lien confirmé : vous avez maintenant accès aux informations de cet élève."
        else "Demande refusée : aucun accès n'a été ouvert. L'établissement en est informé."

    fun intention(id: String, accepter: Boolean) = "lien-en-attente:$id:$accepter"
}

suspend fun ApiClient.mesLiensEnAttente(): List<LienEnAttente> =
    get("/dossier/mes-liens-en-attente", ListSerializer(LienEnAttente.serializer()))

suspend fun ApiClient.repondreLienEnAttente(id: String, accepter: Boolean, cle: String? = null) {
    postSansReponse("/dossier/mes-liens-en-attente/${ApiClient.seg(id)}/reponse", json.encodeToString(ReponseLienCorps.serializer(), ReponseLienCorps(accepter)), cle)
}
