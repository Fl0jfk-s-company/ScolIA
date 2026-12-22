package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// « Internat : installation et bilan » (socle 41, côté famille ; suite du module « Internat de mon enfant ») : réserver, déplacer
// ou annuler le créneau d'installation de l'interne à la rentrée, et lire le bilan de la semaine publié par l'internat.
// Sources : `ent-types/src/internat_rentree.rs` (`InstallationFamilleDto`, `CreneauxDto`, `ReservationSaisieDto`,
// `ReservationDto`) et `ent-types/src/internat_bilan.rs` (`BilanPublieDto`) ; routes `GET /internat/installation/famille`,
// `POST /internat/installation/reservations`, `POST /internat/installation/reservations/{id}/annuler`,
// `GET /internat/bilans/famille?eleve_id=`.
// Le serveur juge tout : lien parent-enfant, fenêtre de réservation ouverte, places restantes, créneau passé, un seul créneau
// par enfant (réserver à nouveau = déplacer). L'appli ne calcule aucune règle. Un bilan n'est vu qu'une fois publié par
// l'internat, sans identifiant de fait de liaison. Rien en cache hors ligne. Les vœux de cohabitation et les séparations
// restent sur le web (l'année scolaire de la répartition n'est pas portée par l'API famille).

@Serializable
data class CreneauInstallation(
    val jour: String,
    val debut: String,
    val fin: String,
    val places: Int = 0,
    val restantes: Int = 0,
)

@Serializable
data class CreneauxInstallation(
    @SerialName("campagne_id") val campagneId: String,
    val titre: String,
    val lieu: String? = null,
    val ouverte: Boolean = false,
    @SerialName("ouverte_du") val ouverteDu: String = "",
    @SerialName("ouverte_au") val ouverteAu: String = "",
    val creneaux: List<CreneauInstallation> = emptyList(),
)

@Serializable
data class ReservationInstallation(
    val id: String,
    @SerialName("campagne_id") val campagneId: String,
    @SerialName("eleve_id") val eleveId: String,
    val jour: String,
    val debut: String,
    val fin: String,
    /** `confirmee` ou `annulee`. */
    val statut: String,
    @SerialName("par_l_internat") val parLInternat: Boolean = false,
)

@Serializable
data class InstallationFamille(
    @SerialName("eleve_id") val eleveId: String,
    val prenom: String,
    val creneaux: CreneauxInstallation,
    val reservation: ReservationInstallation? = null,
)

/** Corps de `POST /internat/installation/reservations` : le POST vaut confirmation (jamais un GET qui confirme). */
@Serializable
data class ReservationInstallationSaisie(
    @SerialName("campagne_id") val campagneId: String,
    @SerialName("eleve_id") val eleveId: String,
    val jour: String,
    val debut: String,
)

@Serializable
data class LigneBilanPublie(
    /** `nuits`, `absence`, `retard`, `fait_publie` ou `sortie_a_venir`. */
    val nature: String,
    val texte: String,
)

@Serializable
data class BilanInternatPublie(
    val id: String,
    @SerialName("semaine_du") val semaineDu: String,
    @SerialName("publie_le") val publieLe: String = "",
    val lignes: List<LigneBilanPublie> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object InternatInstallation {
    val MODULE = Module("INTERNAT_INSTALLATION", "Internat : installation et bilan", 178, "calendrier")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.FAMILLE }

    const val CHEMIN_INSTALLATION = "/internat/installation/famille"
    const val CHEMIN_RESERVATIONS = "/internat/installation/reservations"
    const val CHEMIN_BILANS = "/internat/bilans/famille"

    const val AUCUNE_INSTALLATION = "Aucun créneau d'installation n'est proposé pour le moment."
    const val AUCUN_BILAN = "Aucun bilan de la semaine n'a encore été publié."
    const val FENETRE_FERMEE = "La réservation des créneaux n'est pas ouverte."
    const val COMPLET = "Aucun créneau libre : contactez l'internat."
    const val MENTION_WEB =
        "Les demandes de séparation et l'acceptation de chambre se gèrent sur le web."
    const val RESERVE = "Le créneau est réservé."
    const val ANNULE = "La réservation est annulée."

    fun cheminAnnuler(id: String) = "$CHEMIN_RESERVATIONS/${ApiClient.seg(id)}/annuler"

    fun cheminBilans(eleveId: String) = "$CHEMIN_BILANS?eleve_id=${ApiClient.q(eleveId)}"

    /** `09:00:00` ou `09:00` → `9 h 00` ; une heure illisible est rendue telle quelle. */
    fun heure(h: String): String {
        val p = h.split(':')
        val hh = p.getOrNull(0)?.toIntOrNull()
        val mm = p.getOrNull(1)?.toIntOrNull()
        return if (hh != null && mm != null && hh in 0..23 && mm in 0..59) "$hh h ${mm.toString().padStart(2, '0')}" else h
    }

    /** « de 9 h 00 à 9 h 30 ». */
    fun plage(debut: String, fin: String) = "de ${heure(debut)} à ${heure(fin)}"

    /** « Lundi 31 août, de 9 h 00 à 9 h 30 ». */
    fun libelleCreneau(c: CreneauInstallation) = "${Cantine.libelleJour(c.jour)}, ${plage(c.debut, c.fin)}"

    fun libelleReservation(r: ReservationInstallation): String =
        "${Cantine.libelleJour(r.jour)}, ${plage(r.debut, r.fin)}"

    /** Seule une réservation confirmée est active (et donc annulable). */
    fun active(r: ReservationInstallation?) = r != null && r.statut == "confirmee"

    /** Chronologique (jour, puis heure) ; ordre stable. */
    fun ordonner(l: List<CreneauInstallation>): List<CreneauInstallation> =
        l.sortedWith(compareBy<CreneauInstallation> { it.jour }.thenBy { it.debut })

    /** Créneaux libres, proposés seulement si la fenêtre est ouverte ; le serveur reste juge. */
    fun proposables(i: InstallationFamille): List<CreneauInstallation> =
        if (!i.creneaux.ouverte) emptyList() else ordonner(i.creneaux.creneaux.filter { it.restantes > 0 })

    /** Le créneau choisi est déjà celui de l'enfant. */
    fun estLeSien(i: InstallationFamille, c: CreneauInstallation): Boolean {
        val r = i.reservation
        return active(r) && r!!.jour == c.jour && r.debut == c.debut
    }

    /** Phrase d'état d'un enfant : réservé, à réserver, fermé ou complet. */
    fun etat(i: InstallationFamille): String {
        val r = i.reservation
        return when {
            active(r) -> "Installation de ${i.prenom} : ${libelleReservation(r!!)}" + if (r.parLInternat) " (réservé par l'internat)." else "."
            !i.creneaux.ouverte -> FENETRE_FERMEE
            proposables(i).isEmpty() -> COMPLET
            else -> "Choisissez un créneau pour l'installation de ${i.prenom}."
        }
    }

    /** Les enfants dont la campagne est ouverte ou déjà réservée d'abord, puis par prénom (ordre stable). */
    fun trier(l: List<InstallationFamille>): List<InstallationFamille> =
        l.sortedWith(compareBy<InstallationFamille> { !(it.creneaux.ouverte || active(it.reservation)) }.thenBy { it.prenom }.thenBy { it.eleveId })

    fun libelleNature(n: String) = when (n) {
        "nuits" -> "Nuits"
        "absence" -> "Absences"
        "retard" -> "Retards"
        "fait_publie" -> "Vie à l'internat"
        "sortie_a_venir" -> "Sortie à venir"
        else -> "Information"
    }

    /** « Semaine du 07/09/2026 ». */
    fun titreBilan(b: BilanInternatPublie) = "Semaine du ${Internat.date(b.semaineDu)}"

    /** La semaine la plus récente d'abord ; à égalité, par identifiant. */
    fun ordonnerBilans(l: List<BilanInternatPublie>): List<BilanInternatPublie> =
        l.sortedWith(compareByDescending<BilanInternatPublie> { it.semaineDu }.thenBy { it.id })

    fun intention(verbe: String, cle: String): String = "internat-installation-$verbe:$cle"

    /** Intentions sœurs d'un enfant : un succès oublie aussi les clés gardées d'un autre créneau (sinon A, B puis A rejouerait l'ancienne réponse). */
    fun familleReserver(eleveId: String) = "internat-installation-reserver:$eleveId:"

    /** Ce que l'annulation entraîne : fenêtre fermée, la famille ne pourra plus réserver (le serveur refuse). */
    fun consequenceAnnulation(i: InstallationFamille): String =
        if (i.creneaux.ouverte) "Vous pourrez choisir un autre créneau si des places restent." else "Vous ne pourrez plus réserver : contactez l'internat."

    fun intentionReserver(s: ReservationInstallationSaisie) = intention("reserver", "${s.eleveId}:${s.jour}:${s.debut}")
}

// ---------- Appels ----------

/** Pour chaque enfant interne : créneaux restants de la campagne et réservation (lien parent-enfant jugé par le serveur). */
suspend fun ApiClient.installationsFamille(): List<InstallationFamille> =
    get(InternatInstallation.CHEMIN_INSTALLATION, ListSerializer(InstallationFamille.serializer()))

/** Réserve (ou déplace) le créneau d'un enfant. `cle` : clé d'idempotence de l'intention, rejouée en cas de doute. */
suspend fun ApiClient.reserverInstallation(corps: ReservationInstallationSaisie, cle: String? = null): ReservationInstallation =
    post(
        InternatInstallation.CHEMIN_RESERVATIONS,
        json.encodeToString(ReservationInstallationSaisie.serializer(), corps),
        ReservationInstallation.serializer(),
        cle = cle,
    )

/** Annule une réservation d'installation (rejouable sans effet). */
suspend fun ApiClient.annulerInstallation(id: String, cle: String? = null): ReservationInstallation =
    post(InternatInstallation.cheminAnnuler(id), "{}", ReservationInstallation.serializer(), cle = cle)

/** Bilans de la semaine publiés pour un enfant. */
suspend fun ApiClient.bilansInternatFamille(eleveId: String): List<BilanInternatPublie> =
    get(InternatInstallation.cheminBilans(eleveId), ListSerializer(BilanInternatPublie.serializer()))
