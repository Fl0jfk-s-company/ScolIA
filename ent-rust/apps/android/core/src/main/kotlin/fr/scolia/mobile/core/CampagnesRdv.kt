package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Campagnes de rendez-vous, côté famille (socle 19, AG5) ----------
// Sources : `ent-types/src/agenda.rs`, `ent-api/src/agenda.rs` ; affichage : `ent-web-app/src/modules/agenda/campagnes.rs`.
// Droits, fenêtre d'ouverture, capacité et plafonds sont décidés par le serveur ; rien gardé sur le téléphone.

@Serializable
data class CampagneOuverte(
    val id: String,
    val nom: String,
    @SerialName("duree_min") val dureeMin: Int,
    @SerialName("fermeture_le") val fermetureLe: String? = null,
)

@Serializable
data class CreneauCampagne(
    val id: String,
    @SerialName("hote_user_id") val hoteUserId: String,
    @SerialName("hote_nom") val hoteNom: String? = null,
    @SerialName("salle_libelle") val salleLibelle: String? = null,
    val modalite: String,
    val debut: String,
    val fin: String,
    val libre: Boolean,
    @SerialName("deja_reserve_rdv_id") val dejaReserveRdvId: String? = null,
)

@Serializable
data class ReservationCreneau(@SerialName("eleve_id") val eleveId: String)

@Serializable
data class InscriptionAttente(
    @SerialName("hote_user_id") val hoteUserId: String,
    @SerialName("eleve_id") val eleveId: String,
)

/** Un rendez-vous de campagne à venir de la personne qui reçoit (« ma soirée »). */
@Serializable
data class LigneSoiree(
    val campagne: String,
    @SerialName("eleve_nom") val eleveNom: String? = null,
    val salle: String? = null,
    val modalite: String,
    val debut: String,
)

/** Les créneaux d'un hôte dans une campagne. */
data class HoteCampagne(val hoteUserId: String, val nom: String, val creneaux: List<CreneauCampagne>) {
    /** L'enfant a déjà un rendez-vous avec cet hôte. */
    val pris: Boolean get() = creneaux.any { it.dejaReserveRdvId != null }

    /** Créneaux à proposer : aucun si le rendez-vous est déjà pris. */
    val reservables: List<CreneauCampagne> get() = if (pris) emptyList() else creneaux.filter { it.libre }

    /** Liste d'attente : seulement quand tout est complet et rien n'est pris. */
    val attentePossible: Boolean get() = !pris && creneaux.none { it.libre }
}

object CampagnesRdv {
    /** Regroupés par hôte, dans l'ordre reçu du serveur. */
    fun parHote(l: List<CreneauCampagne>): List<HoteCampagne> =
        l.groupBy { it.hoteUserId }.map { (id, c) -> HoteCampagne(id, c.first().hoteNom.orEmpty(), c) }

    fun libelleCreneau(c: CreneauCampagne): String = listOfNotNull(
        MesRendezVous.moment(c.debut),
        MesRendezVous.libelleModalite(c.modalite),
        c.salleLibelle,
    ).joinToString(" · ")

    fun libelleSoiree(l: LigneSoiree): String = listOfNotNull(
        MesRendezVous.moment(l.debut),
        l.eleveNom?.takeIf { it.isNotBlank() },
        MesRendezVous.libelleModalite(l.modalite),
        l.salle,
    ).joinToString(" · ")

    fun resume(c: CampagneOuverte): String = listOfNotNull(
        "Créneaux de ${c.dureeMin} min",
        c.fermetureLe?.let { "réservations jusqu'au ${MesRendezVous.moment(it)}" },
    ).joinToString(" · ")
}

// ---------- Appels (lecture directe : aucune copie hors ligne) ----------

suspend fun ApiClient.campagnesOuvertes(eleveId: String): List<CampagneOuverte> =
    get("/agenda/campagnes-ouvertes?eleve_id=${ApiClient.q(eleveId)}", ListSerializer(CampagneOuverte.serializer()))

suspend fun ApiClient.maSoiree(): List<LigneSoiree> =
    get("/agenda/campagnes-ma-soiree", ListSerializer(LigneSoiree.serializer()))

suspend fun ApiClient.creneauxCampagne(campagneId: String, eleveId: String): List<CreneauCampagne> = get(
    "/agenda/campagnes/${ApiClient.seg(campagneId)}/creneaux?eleve_id=${ApiClient.q(eleveId)}",
    ListSerializer(CreneauCampagne.serializer()),
)

suspend fun ApiClient.reserverCreneauCampagne(creneauId: String, eleveId: String, cle: String? = null) {
    envoyerSansReponse(
        "POST", "/agenda/campagne-creneaux/${ApiClient.seg(creneauId)}/reserver",
        json.encodeToString(ReservationCreneau.serializer(), ReservationCreneau(eleveId)), cle,
    )
}

suspend fun ApiClient.inscrireAttenteCampagne(campagneId: String, hoteUserId: String, eleveId: String, cle: String? = null) {
    envoyerSansReponse(
        "POST", "/agenda/campagnes/${ApiClient.seg(campagneId)}/attente",
        json.encodeToString(InscriptionAttente.serializer(), InscriptionAttente(hoteUserId, eleveId)), cle,
    )
}
