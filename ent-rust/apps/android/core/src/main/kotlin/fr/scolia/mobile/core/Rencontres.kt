package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json

// ---------- Rencontres parents-professeurs (socle 8, S28 : prise de rendez-vous des familles) ----------
// Sources : `ent-db/src/rencontres.rs` (`RencontreFamille`, `EnseignantCreneaux`, `CreneauVu`, `LignePlanning`),
// `ent-api/src/communication_s28.rs` (`/famille/rencontres`, `/famille/rencontres/{id}/enfants/{eleve_id}/creneaux`,
// `/rencontres/creneaux/{id}/reserver|annuler`). La famille voit les créneaux libres de chaque enseignant de la classe de
// son enfant, réserve et annule le sien. Le serveur décide de tout (rencontre ouverte, un seul rendez-vous par heure,
// créneau déjà pris, droits) ; l'organisation, le planning et la présence restent sur le web (D-003). Jamais le nom ni
// l'enfant d'une autre famille dans ces données.

/** `GET /famille/rencontres` : une rencontre ouverte pour un enfant de la famille. */
@Serializable
data class RencontreFamille(
    @SerialName("rencontre_id") val rencontreId: String,
    val titre: String,
    @SerialName("classe_libelle") val classeLibelle: String = "",
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_prenom") val elevePrenom: String = "",
)

/** Un créneau tel que le voit la famille. `etat` : `libre`, `reserve_par_moi`, `reserve_pour_cet_enfant` ou `indisponible`. */
@Serializable
data class CreneauVu(
    val id: String,
    val debut: String,
    val fin: String,
    val etat: String,
    @SerialName("en_visio") val enVisio: Boolean = false,
)

/** `GET /famille/rencontres/{id}/enfants/{eleve_id}/creneaux` : un enseignant de la classe et ses créneaux. */
@Serializable
data class EnseignantCreneaux(
    @SerialName("enseignant_user_id") val enseignantUserId: String,
    val nom: String,
    val matieres: String = "",
    val creneaux: List<CreneauVu> = emptyList(),
)

/** Réponse de `POST /rencontres/creneaux/{id}/reserver` et `.../annuler` : le créneau après l'opération. */
@Serializable
data class RendezVous(
    @SerialName("creneau_id") val creneauId: String,
    @SerialName("rencontre_id") val rencontreId: String,
    @SerialName("enseignant_user_id") val enseignantUserId: String,
    @SerialName("enseignant_nom") val enseignantNom: String? = null,
    val debut: String,
    val fin: String,
    /** `libre` ou `reserve`. */
    val statut: String,
)

@Serializable
data class ReserverBody(@SerialName("eleve_id") val eleveId: String)

/** Rencontres parents-professeurs : la famille réserve et annule un créneau avec chaque enseignant. Famille seulement. */
val MODULE_RENCONTRES = Module("RENCONTRES", "Rencontres", 190, "calendrier")

val declarationRencontres = declarer(MODULE_RENCONTRES) { it.profil == Profil.FAMILLE }

/** Logique d'écran pure (testée hors Android). Le serveur reste la référence pour toute règle. */
object Rencontres {
    const val ETAT_LIBRE = "libre"
    const val ETAT_MIEN = "reserve_par_moi"
    const val ETAT_AUTRE_RESPONSABLE = "reserve_pour_cet_enfant"
    const val ETAT_INDISPONIBLE = "indisponible"

    /** Après une erreur de transport l'issue est incertaine : rouvrir la liste dit si le rendez-vous est pris. */
    const val MESSAGE_COUPURE = "La connexion a échoué : le rendez-vous n'est peut-être pas enregistré. Réessayez (il ne sera pas pris deux fois) ou rouvrez la liste des créneaux pour vérifier."

    fun reserverPossible(c: CreneauVu) = c.etat == ETAT_LIBRE
    fun annulerPossible(c: CreneauVu) = c.etat == ETAT_MIEN

    /** Créneaux utiles à l'écran : l'indisponible (pris par une autre famille ou bloqué) n'apporte rien et n'est pas listé. */
    fun visibles(e: EnseignantCreneaux): List<CreneauVu> =
        e.creneaux.filter { it.etat != ETAT_INDISPONIBLE }.sortedBy { it.debut }

    /** Mes rendez-vous de la rencontre, dans l'ordre du temps : un résumé en tête d'écran. */
    fun mesRendezVous(l: List<EnseignantCreneaux>): List<Pair<EnseignantCreneaux, CreneauVu>> =
        l.flatMap { e -> e.creneaux.filter { it.etat == ETAT_MIEN }.map { e to it } }.sortedBy { it.second.debut }

    fun libelleEtat(etat: String) = when (etat) {
        ETAT_LIBRE -> "Libre"
        ETAT_MIEN -> "Votre rendez-vous"
        ETAT_AUTRE_RESPONSABLE -> "Réservé par l'autre responsable"
        ETAT_INDISPONIBLE -> "Indisponible"
        else -> etat
    }

    /** `28/11/2026 à 17h30 – 17h45` ; brut si illisible. */
    fun libelleCreneau(c: CreneauVu, zone: java.time.ZoneId = java.time.ZoneId.systemDefault()): String {
        val debut = Individu.dateHeure(c.debut, zone)
        val fin = Individu.dateHeure(c.fin, zone)
        // Même jour : on n'écrit pas la date deux fois.
        return if (debut.take(10) == fin.take(10) && debut.length == fin.length) "$debut – ${fin.substringAfter("à ")}" else "$debut – $fin"
    }

    fun libelleRendezVous(e: EnseignantCreneaux, c: CreneauVu, zone: java.time.ZoneId = java.time.ZoneId.systemDefault()) =
        "${e.nom} · ${libelleCreneau(c, zone)}"

    fun libelleResultat(r: RendezVous) =
        if (r.statut == "reserve") "Rendez-vous enregistré avec ${r.enseignantNom ?: "l'enseignant"}." else "Rendez-vous annulé."

    /** Intentions d'écriture (idempotence) : même créneau, même enfant, même intention tant que l'issue est incertaine. */
    fun intentionReserver(creneauId: String, eleveId: String) = "rencontre-reserver:$creneauId:$eleveId"
    fun intentionAnnuler(creneauId: String) = "rencontre-annuler:$creneauId"

}

// ---------- Appels ----------

suspend fun ApiClient.rencontresFamille(): List<RencontreFamille> =
    get("/famille/rencontres", ListSerializer(RencontreFamille.serializer()))

suspend fun ApiClient.creneauxRencontre(rencontreId: String, eleveId: String): List<EnseignantCreneaux> =
    get(
        "/famille/rencontres/${ApiClient.seg(rencontreId)}/enfants/${ApiClient.seg(eleveId)}/creneaux",
        ListSerializer(EnseignantCreneaux.serializer()),
    )

/** `cle` : même clé pour le même rendez-vous tant que l'issue est incertaine (voir `ClesIntention`). */
suspend fun ApiClient.reserverCreneau(creneauId: String, eleveId: String, cle: String? = null): RendezVous =
    post(
        "/rencontres/creneaux/${ApiClient.seg(creneauId)}/reserver",
        json.encodeToString(ReserverBody.serializer(), ReserverBody(eleveId)),
        RendezVous.serializer(),
        cle = cle,
    )

/** Une famille n'a pas de motif à donner : le corps est vide et le serveur ignore tout motif d'une famille. */
suspend fun ApiClient.annulerCreneau(creneauId: String, cle: String? = null): RendezVous =
    post("/rencontres/creneaux/${ApiClient.seg(creneauId)}/annuler", "{}", RendezVous.serializer(), cle = cle)
