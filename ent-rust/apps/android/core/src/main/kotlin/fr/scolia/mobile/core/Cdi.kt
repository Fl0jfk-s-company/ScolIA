package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer

// ---------- CDI : mes prêts, réservations, prolongation (socle 45, lot BIB3) ----------
// Sources : `ent-db/src/cdi_reservation.rs` (`MesPrets`, `ReservationVue`, `PretsEnfant`), `cdi_pret.rs` (`PretVue`),
// `cdi.rs` (`NoticeVue`) et `ent-api/src/cdi.rs`. L'emprunteur est toujours celui de la session : aucune route ne reçoit
// d'identifiant de personne (R-CDI1). La famille voit des nombres et une échéance, **jamais un titre** (R-CDI3). Le
// comptoir (prêt, retour, catalogage) reste sur le web. Rien n'est gardé hors ligne (`/cdi/`).

@Serializable
data class PretCdi(
    val id: String,
    val titre: String? = null,
    @SerialName("code_barres") val codeBarres: String = "",
    /** Date `AAAA-MM-JJ`. */
    val echeance: String,
    val prolongations: Int = 0,
    @SerialName("en_retard") val enRetard: Boolean = false,
)

@Serializable
data class ReservationCdi(
    val id: String,
    @SerialName("notice_id") val noticeId: String,
    val titre: String? = null,
    /** `en_attente` ou `disponible`. */
    val etat: String,
    val rang: Long? = null,
    @SerialName("expire_le") val expireLe: String? = null,
)

/** `GET /cdi/moi/prets`. */
@Serializable
data class MesPretsCdi(
    val prets: List<PretCdi> = emptyList(),
    val reservations: List<ReservationCdi> = emptyList(),
)

/** `GET /cdi/enfants/{eleve_id}/prets` : des nombres et une échéance, aucun titre. */
@Serializable
data class PretsEnfantCdi(
    @SerialName("en_cours") val enCours: Long = 0,
    @SerialName("en_retard") val enRetard: Long = 0,
    @SerialName("prochaine_echeance") val prochaineEcheance: String? = null,
)

@Serializable
data class AuteurCdi(val nom: String, val prenom: String? = null)

/** `GET /cdi/notices?q=` : une notice du catalogue, avec la disponibilité des exemplaires. */
@Serializable
data class NoticeCdi(
    val id: String,
    val titre: String,
    @SerialName("sous_titre") val sousTitre: String? = null,
    val auteurs: List<AuteurCdi> = emptyList(),
    val exemplaires: Long = 0,
    val disponibles: Long = 0,
)

@Serializable
data class ReserverCdiBody(@SerialName("notice_id") val noticeId: String)

@Serializable
data class ReglagePretMobileCdi(@SerialName("pret_mobile") val pretMobile: Boolean = false)

/** Une demande de prêt faite au téléphone, en attente du comptoir ou refusée. */
@Serializable
data class DemandePretCdi(
    val id: String,
    val titre: String,
    val etat: String,
    @SerialName("motif_refus") val motifRefus: String? = null,
)

@Serializable
data class DemanderPretCdiBody(@SerialName("code_barres") val codeBarres: String)

@Serializable
data class RessourceCdi(val id: String, val titre: String, val adresse: String, val rubrique: String = "")

@Serializable
data class InfosCdi(val reglement: String = "", val ressources: List<RessourceCdi> = emptyList())

/** CDI-195 : un créneau réservable, et ma place s'il y en a une. */
@Serializable
data class PlaceCdi(
    val jour: String,
    val debut: String,
    val fin: String,
    val restantes: Int = 0,
    val empechement: String? = null,
    @SerialName("ma_venue") val maVenue: String? = null,
)

@Serializable
data class ReserverPlaceCdiBody(val jour: String, val debut: String, val fin: String)

/** Manuels scolaires d'un élève : ses exemplaires, et la réception à confirmer s'il y en a une demandée. */
@Serializable
data class ManuelCdi(val titre: String, @SerialName("code_barres") val codeBarres: String = "")

@Serializable
data class AccuseManuelsCdi(
    val id: String,
    val liste: List<String> = emptyList(),
    @SerialName("demande_le") val demandeLe: String,
    @SerialName("accuse_le") val accuseLe: String? = null,
)

/** `GET /cdi/moi/manuels` et `GET /cdi/enfants/{eleve_id}/manuels`. */
@Serializable
data class ManuelsEleveCdi(val manuels: List<ManuelCdi> = emptyList(), val accuse: AccuseManuelsCdi? = null)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide (maximum, retards, file). */
object Cdi {
    const val PREFIXE_CHEMINS = "/cdi/"

    val MODULE = Module("CDI", "CDI", 185, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.ELEVE || c.profil == Profil.FAMILLE }

    fun jour(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso

    fun libellePret(p: PretCdi): String = (p.titre?.takeIf { it.isNotBlank() } ?: "Document") + if (p.enRetard) " (en retard)" else ""

    fun libelleEcheance(p: PretCdi): String = "à rendre le ${jour(p.echeance)}" + if (p.prolongations > 0) " · prolongé ${p.prolongations} fois" else ""

    fun libelleReservation(r: ReservationCdi): String = when (r.etat) {
        "disponible" -> "Disponible" + (r.expireLe?.let { " jusqu'au ${jour(it)}" } ?: "")
        "en_attente" -> "En attente" + (r.rang?.let { " · rang $it" } ?: "")
        else -> r.etat
    }

    /** Les prêts en retard d'abord, puis par échéance. */
    fun pretsTries(l: List<PretCdi>): List<PretCdi> = l.sortedWith(compareByDescending<PretCdi> { it.enRetard }.thenBy { it.echeance })

    fun libelleDisponibilite(n: NoticeCdi): String = when {
        n.exemplaires == 0L -> "Aucun exemplaire"
        n.disponibles > 0 -> "${n.disponibles} disponible${if (n.disponibles > 1) "s" else ""} sur ${n.exemplaires}"
        else -> "Tout est sorti : tu peux réserver"
    }

    /** Une réservation n'a de sens que si tous les exemplaires sont sortis (le serveur refuse sinon). */
    fun reservable(n: NoticeCdi): Boolean = n.exemplaires > 0 && n.disponibles == 0L

    const val PHRASE_VIE_PRIVEE =
        "Pour sa vie privée, le titre des documents empruntés par votre enfant n'est pas affiché, sauf, avant 15 ans, après un long retard."

    fun libelleFamille(p: PretsEnfantCdi): String = when {
        p.enCours == 0L -> "Aucun prêt en cours"
        p.enRetard > 0 -> "${p.enCours} prêt${if (p.enCours > 1) "s" else ""} en cours, dont ${p.enRetard} en retard"
        else -> "${p.enCours} prêt${if (p.enCours > 1) "s" else ""} en cours"
    }

    fun libelleDemande(d: DemandePretCdi): String = when (d.etat) {
        "en_attente" -> "En attente de validation au comptoir"
        "refusee" -> "Refusée" + (d.motifRefus?.let { " : $it" } ?: "")
        else -> d.etat
    }

    fun libellePlace(p: PlaceCdi): String = "${jour(p.jour)} de ${p.debut.take(5)} à ${p.fin.take(5)}"

    fun detailPlace(p: PlaceCdi): String = when {
        p.maVenue != null -> "Réservée"
        p.empechement != null -> p.empechement
        else -> "${p.restantes} place${if (p.restantes > 1) "s" else ""}"
    }

    fun intentionPlace(p: PlaceCdi): String = "cdi-place:${p.jour}:${p.debut}"

    fun intentionManuels(accuseId: String): String = "cdi-manuels:$accuseId"

    fun phraseAccuse(a: AccuseManuelsCdi): String =
        a.accuseLe?.let { "Réception confirmée le ${jour(it)}" } ?: "Le CDI attend votre confirmation depuis le ${jour(a.demandeLe)}."

    fun intentionDemande(code: String): String = "cdi-demande:$code"

    fun intentionProlongation(pretId: String): String = "cdi-prolonge:$pretId"

    fun intentionReservation(noticeId: String): String = "cdi-reserve:$noticeId"

    fun intentionAnnulation(reservationId: String): String = "cdi-annule:$reservationId"
}

// ---------- Appels ----------

suspend fun ApiClient.mesPretsCdi(): MesPretsCdi = get("/cdi/moi/prets", MesPretsCdi.serializer())

suspend fun ApiClient.pretsEnfantCdi(eleveId: String): PretsEnfantCdi =
    get("/cdi/enfants/${ApiClient.seg(eleveId)}/prets", PretsEnfantCdi.serializer())

suspend fun ApiClient.chercherNoticesCdi(q: String): List<NoticeCdi> =
    get("/cdi/notices?q=${ApiClient.q(q)}&limite=20", ListSerializer(NoticeCdi.serializer()))

suspend fun ApiClient.placesCdi(): List<PlaceCdi> = get("/cdi/moi/places", ListSerializer(PlaceCdi.serializer()))

suspend fun ApiClient.reserverPlaceCdi(p: PlaceCdi, cle: String? = null) {
    envoyerSansReponse("POST", "/cdi/moi/places", json.encodeToString(ReserverPlaceCdiBody.serializer(), ReserverPlaceCdiBody(p.jour, p.debut, p.fin)), cle)
}

suspend fun ApiClient.annulerPlaceCdi(venueId: String, cle: String? = null) {
    envoyerSansReponse("POST", "/cdi/moi/places/${ApiClient.seg(venueId)}/annulation", "{}", cle)
}

suspend fun ApiClient.infosCdi(): InfosCdi = get("/cdi/infos", InfosCdi.serializer())

suspend fun ApiClient.reglagePretMobileCdi(): ReglagePretMobileCdi = get("/cdi/pret-mobile", ReglagePretMobileCdi.serializer())

suspend fun ApiClient.mesDemandesPretCdi(): List<DemandePretCdi> = get("/cdi/moi/demandes-pret", ListSerializer(DemandePretCdi.serializer()))

suspend fun ApiClient.demanderPretCdi(codeBarres: String, cle: String? = null): DemandePretCdi =
    post("/cdi/moi/demandes-pret", json.encodeToString(DemanderPretCdiBody.serializer(), DemanderPretCdiBody(codeBarres)), DemandePretCdi.serializer(), cle = cle)

suspend fun ApiClient.prolongerPretCdi(pretId: String, cle: String? = null): PretCdi =
    post("/cdi/moi/prets/${ApiClient.seg(pretId)}/prolongation", "{}", PretCdi.serializer(), cle = cle)

suspend fun ApiClient.reserverNoticeCdi(noticeId: String, cle: String? = null): ReservationCdi =
    post("/cdi/moi/reservations", json.encodeToString(ReserverCdiBody.serializer(), ReserverCdiBody(noticeId)), ReservationCdi.serializer(), cle = cle)

suspend fun ApiClient.annulerReservationCdi(reservationId: String, cle: String? = null) {
    envoyerSansReponse("POST", "/cdi/moi/reservations/${ApiClient.seg(reservationId)}/annulation", "{}", cle)
}

/** Titres en retard de plus de trois semaines, seulement avant 15 ans et si l'établissement l'a réglé (le serveur décide). */
suspend fun ApiClient.titresEnRetardCdi(eleveId: String): List<String> =
    get("/cdi/enfants/${ApiClient.seg(eleveId)}/retards", ListSerializer(String.serializer()))

/** Le parent demande les titres empruntés : le documentaliste répond par la messagerie. */
suspend fun ApiClient.demanderTitresCdi(eleveId: String, cle: String? = null) {
    postSansReponse("/cdi/enfants/${ApiClient.seg(eleveId)}/titres/demande", cle = cle)
}

suspend fun ApiClient.mesManuelsCdi(): ManuelsEleveCdi = get("/cdi/moi/manuels", ManuelsEleveCdi.serializer())

suspend fun ApiClient.manuelsEnfantCdi(eleveId: String): ManuelsEleveCdi =
    get("/cdi/enfants/${ApiClient.seg(eleveId)}/manuels", ManuelsEleveCdi.serializer())

/** « J'ai bien reçu ces manuels » : par l'élève ou un titulaire de l'autorité parentale. */
suspend fun ApiClient.accuserManuelsCdi(accuseId: String, cle: String? = null) {
    postSansReponse("/cdi/manuels/accuses/${ApiClient.seg(accuseId)}/confirmation", cle = cle)
}
