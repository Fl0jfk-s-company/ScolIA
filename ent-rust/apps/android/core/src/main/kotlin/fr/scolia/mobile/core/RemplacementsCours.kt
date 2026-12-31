package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Remplacements de cours : demandes adressées à un collègue (socle 15, lot A4 ; ABP-158, 176, 178) ----------
// Sources : `ent-api/src/absences_personnels_reponse.rs` (routes), `ent-types` (`SollicitationDto`). Le collègue voit la séance à
// couvrir et un message neutre (jamais la nature de l'absence), accepte, refuse (sans motif) ou accuse réception d'une désignation.
// Le serveur décide de tout. Jamais en cache hors ligne.

@Serializable
data class SeanceRemplacement(
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    val classe: String,
    @SerialName("matiere_libelle") val matiere: String,
    val salle: String? = null,
)

@Serializable
data class SollicitationCours(
    val id: String,
    val mode: String,
    val etat: String,
    @SerialName("accuse_le") val accuseLe: String? = null,
    val seance: SeanceRemplacement? = null,
    val message: String = "",
)

object RemplacementsCours {
    val MODULE = Module("REMPLACEMENTS_COURS", "Mes remplacements de cours", 266, "calendrier")

    /** Tout membre du personnel : le serveur ne rend que ses propres demandes. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.enseigne }

    const val FAMILLE_INTENTION = "remplacement-cours:"
    const val AUCUN = "Aucun remplacement demandé ou prévu."
    const val ACCEPTE = "Remplacement accepté : merci."
    const val REFUSE = "Refus enregistré."
    const val ACCUSE = "Réception confirmée."
    const val PLUS_OUVERTE = "Cette demande n'est plus ouverte."

    fun aRepondre(s: SollicitationCours) = s.etat == "envoyee"

    fun aConfirmer(s: SollicitationCours) = (s.etat == "designee" || s.etat == "acceptee") && s.accuseLe == null

    fun libelleEtat(s: SollicitationCours) = when {
        aRepondre(s) -> "En attente de votre réponse"
        s.etat == "designee" && s.accuseLe == null -> "Vous êtes désigné : confirmez la réception"
        s.etat == "designee" || s.etat == "acceptee" -> "Prévu"
        else -> "Terminé"
    }

    fun titre(s: SollicitationCours): String {
        val se = s.seance ?: return "Séance à couvrir"
        return "${DemandesEdt.dateFr(se.jour)} de ${DemandesEdt.heureCourte(se.heureDebut)} à ${DemandesEdt.heureCourte(se.heureFin)}"
    }

    fun detail(s: SollicitationCours): String {
        val se = s.seance ?: return s.message
        return listOfNotNull(se.matiere, se.classe, se.salle?.takeIf { it.isNotBlank() }?.let { "salle $it" }).joinToString(" · ")
    }

    /** D'abord ce qui attend une réponse, puis ce qui est à confirmer, puis le reste (ordre du serveur : par heure). */
    fun trier(l: List<SollicitationCours>): List<SollicitationCours> =
        l.sortedBy { if (aRepondre(it)) 0 else if (aConfirmer(it)) 1 else 2 }

    fun intention(action: String, id: String) = "$FAMILLE_INTENTION$action:$id"
}

suspend fun ApiClient.mesRemplacementsCours(): List<SollicitationCours> =
    get("/personnels/absences/mes-sollicitations", ListSerializer(SollicitationCours.serializer()))

suspend fun ApiClient.accepterRemplacement(id: String, cle: String? = null): SollicitationCours =
    post("/personnels/absences/sollicitations/${ApiClient.seg(id)}/accepter", "{}", SollicitationCours.serializer(), cle = cle)

suspend fun ApiClient.refuserRemplacement(id: String, cle: String? = null): SollicitationCours =
    post("/personnels/absences/sollicitations/${ApiClient.seg(id)}/refuser", "{}", SollicitationCours.serializer(), cle = cle)

suspend fun ApiClient.accuserRemplacement(id: String, cle: String? = null): SollicitationCours =
    post("/personnels/absences/sollicitations/${ApiClient.seg(id)}/accuser", "{}", SollicitationCours.serializer(), cle = cle)
