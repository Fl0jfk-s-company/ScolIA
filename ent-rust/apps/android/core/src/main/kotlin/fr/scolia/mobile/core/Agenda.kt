package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate

// ---------- Agenda (socle 19), cahier « à faire » (socle 20), changements d'emploi du temps (socle 10) ----------
// Sources : `ent-types/src/agenda.rs` (`VueAgenda`, `ElementAgenda`, `EvenementDetail`, `ReponseInvitation`, `ReponseCoupon`),
// `ent-api/src/agenda.rs` (`/agenda`, `/agenda/evenements/{id}`, `.../reponse`, `.../coupon`), `ent-types/src/cahier.rs`
// (`AgendaItemDto`, `TravailDto`, `TravailFaitBody`), `ent-api/src/cahier.rs` (`/cahier/agenda`, `/cahier/travaux/{id}/fait`),
// `ent-db/src/edt_remplacement.rs` (`ChangementEdt`) et `ent-api/src/edt_s2.rs` (`/eleves/{id}/edt/changements`).
// Le serveur décide de tout : l'agenda est déjà minimisé pour son lecteur (R-AG5), l'appli n'ajoute aucune règle. Aucune de
// ces lectures ne passe par le cache hors ligne (rendez-vous, convocations : vie privée).

/** Un élément de la vue agenda. `source` : `evenements`, `rendez_vous`, `edt`, `calendrier`, `sorties`, `echeances`… */
@Serializable
data class ElementAgenda(
    val source: String,
    val id: String? = null,
    val titre: String,
    val jour: String,
    @SerialName("jour_fin") val jourFin: String? = null,
    @SerialName("heure_debut") val heureDebut: String? = null,
    @SerialName("heure_fin") val heureFin: String? = null,
    @SerialName("journee_entiere") val journeeEntiere: Boolean = false,
    val lieu: String? = null,
    val statut: String = "",
    val nature: String = "",
    val role: String? = null,
    val reponse: String? = null,
    @SerialName("eleve_id") val eleveId: String? = null,
)

@Serializable
data class SourceIndisponible(val source: String, val raison: String = "")

/** `GET /agenda?du=&au=` : plage de 42 jours au plus. */
@Serializable
data class VueAgenda(
    val du: String,
    val au: String,
    val elements: List<ElementAgenda> = emptyList(),
    @SerialName("sources_indisponibles") val sourcesIndisponibles: List<SourceIndisponible> = emptyList(),
)

@Serializable
data class CouponAgenda(
    val question: String,
    val choix: List<String> = emptyList(),
    val decompte: List<Long>? = null,
    @SerialName("mon_choix") val monChoix: Int? = null,
)

/** `GET /agenda/evenements/{id}`. La liste des participants n'est jamais lue : l'appli n'en a pas besoin. */
@Serializable
data class EvenementAgenda(
    val id: String,
    @SerialName("type_code") val typeCode: String = "",
    val titre: String,
    val description: String? = null,
    val jour: String,
    @SerialName("jour_fin") val jourFin: String? = null,
    @SerialName("heure_debut") val heureDebut: String? = null,
    @SerialName("heure_fin") val heureFin: String? = null,
    @SerialName("journee_entiere") val journeeEntiere: Boolean = false,
    val lieu: String? = null,
    val statut: String = "",
    @SerialName("motif_annulation") val motifAnnulation: String? = null,
    @SerialName("organisateur_nom") val organisateurNom: String? = null,
    @SerialName("je_suis_organisateur") val jeSuisOrganisateur: Boolean = false,
    @SerialName("ma_reponse") val maReponse: String? = null,
    @SerialName("nb_oui") val nbOui: Long = 0,
    @SerialName("nb_non") val nbNon: Long = 0,
    @SerialName("nb_peut_etre") val nbPeutEtre: Long = 0,
    @SerialName("nb_en_attente") val nbEnAttente: Long = 0,
    val coupon: CouponAgenda? = null,
)

@Serializable
data class ReponseInvitationBody(val reponse: String, @SerialName("motif_excuse") val motifExcuse: String? = null)

@Serializable
data class ReponseCouponBody(val choix: Int)

/** Réponses possibles à une invitation, dans l'ordre d'affichage. */
enum class ReponseAgenda(val code: String, val libelle: String) {
    OUI("oui", "Je viens"),
    PEUT_ETRE("peut_etre", "Peut-être"),
    NON("non", "Je ne viens pas"),
}

/** Fichier joint à un travail (`PieceCahierDto`) ; ouvert par un lien court émis après contrôle des droits. */
@Serializable
data class PieceTravail(
    val id: String,
    val nom: String,
    @SerialName("mime_type") val mimeType: String = "",
    @SerialName("taille_octets") val tailleOctets: Int = 0,
)

@Serializable
data class LienPieceCahier(val url: String)

/** Travail du cahier de textes (`TravailDto`). */
@Serializable
data class TravailCahier(
    val id: String,
    @SerialName("matiere_libelle") val matiereLibelle: String = "",
    val auteur: String = "",
    /** `a_faire`, `a_rendre`, `controle`. */
    @SerialName("type_travail") val typeTravail: String = "a_faire",
    val titre: String = "",
    val consigne: String = "",
    @SerialName("pour_le") val pourLe: String,
    @SerialName("duree_estimee_min") val dureeEstimeeMin: Int? = null,
    @SerialName("rendu_en_ligne") val renduEnLigne: Boolean = false,
    val pieces: List<PieceTravail> = emptyList(),
    /** Présent quand des exercices en ligne sont joints : identifiant à passer à la passation. */
    @SerialName("exercices_travail_id") val exercicesTravailId: String? = null,
)

@Serializable
data class RemiseCahier(
    /** `rendu`, `corrige`. */
    val statut: String = "",
    @SerialName("en_retard") val enRetard: Boolean = false,
    @SerialName("retour_commentaire") val retourCommentaire: String? = null,
)

/** `GET /cahier/agenda?du=&au=[&eleve_id=]` : un travail et l'état de l'élève (CDT-08). */
@Serializable
data class TravailAFaire(
    val travail: TravailCahier,
    val fait: Boolean = false,
    val vu: Boolean = false,
    val remise: RemiseCahier? = null,
)

@Serializable
data class TravailFaitBody(val fait: Boolean)

/** `GET /eleves/{id}/edt/changements?du=&au=` : aucun motif libre, seulement un motif public éventuel. */
@Serializable
data class ChangementEdt(
    @SerialName("creneau_id") val creneauId: String,
    val jour: String,
    /** `annulation`, `remplacement`, `changement_salle`, `deplacement`. */
    val nature: String,
    @SerialName("matiere_libelle") val matiereLibelle: String = "",
    val classe: String = "",
    @SerialName("heure_debut") val heureDebut: String = "",
    @SerialName("heure_fin") val heureFin: String = "",
    @SerialName("nouvelle_salle") val nouvelleSalle: String? = null,
    @SerialName("remplacant_nom") val remplacantNom: String? = null,
    @SerialName("nouveau_jour") val nouveauJour: String? = null,
    @SerialName("nouvelle_heure_debut") val nouvelleHeureDebut: String? = null,
    @SerialName("nouvelle_heure_fin") val nouvelleHeureFin: String? = null,
    @SerialName("motif_public") val motifPublic: String? = null,
)

/** Logique d'écran pure (testée hors Android). Le serveur reste la référence pour les droits et la minimisation. */
object AgendaMobile {
    /** Agenda (socle 19) : événements, rendez-vous et échéances de la personne, ou de l'enfant pour une famille. Tous les profils. */
    val MODULE = Module("CALENDRIER", "Agenda", 85, "calendrier")

    val DECLARATION: DeclarationModule = declarer(MODULE, 7) { true }

    /** Chemins de ce lot : aucune lecture ne doit passer par le cache hors ligne. */
    val PREFIXES_CHEMINS = listOf("/agenda", "/cahier/agenda", "/cahier/travaux/")

    /** Durée de la plage affichée (le serveur refuse 42 jours ou plus). */
    const val JOURS_AFFICHES = 14

    /** Sources demandées : `echeances`, `partages` et `sorties` ne sont pas encore branchées côté serveur (message permanent sinon). */
    const val SOURCES = "evenements,rendez_vous,edt,calendrier,semaine_etablissement"

    fun hhmm(h: String?): String? = h?.takeIf { it.length >= 5 }?.take(5)

    fun plage(depuis: LocalDate, jours: Int = JOURS_AFFICHES): Pair<String, String> =
        depuis.toString() to depuis.plusDays((jours - 1).toLong().coerceIn(0, 40)).toString()

    /** Éléments classés par jour puis par heure (une journée entière avant les heures), jours croissants. */
    fun parJour(v: VueAgenda): List<Pair<String, List<ElementAgenda>>> =
        v.elements.groupBy { it.jour }.toSortedMap().map { (j, l) ->
            j to l.sortedWith(compareBy({ !it.journeeEntiere }, { it.heureDebut ?: "" }, { it.titre }))
        }

    fun horaire(e: ElementAgenda): String = horaire(e.journeeEntiere, e.jour, e.jourFin, e.heureDebut, e.heureFin)

    fun horaire(entiere: Boolean, jour: String, jourFin: String?, debut: String?, fin: String?): String {
        val plusieursJours = jourFin != null && jourFin > jour
        return when {
            entiere && plusieursJours -> "Du ${dateCourte(jour)} au ${dateCourte(jourFin!!)}"
            entiere -> "Toute la journée"
            hhmm(debut) != null && hhmm(fin) != null -> "${hhmm(debut)}–${hhmm(fin)}"
            hhmm(debut) != null -> "à ${hhmm(debut)}"
            else -> ""
        }
    }

    private val MOIS = listOf("", "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc.")
    private val JOURS = listOf("", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche")

    /** `2026-12-07` → `07/12`. */
    fun dateCourte(iso: String): String {
        val d = iso.take(10).split('-')
        return if (d.size == 3) "${d[2]}/${d[1]}" else iso
    }

    /** `2026-12-07` → `lundi 7 déc.` ; une date illisible est rendue telle quelle. */
    fun titreJour(iso: String): String = try {
        val d = LocalDate.parse(iso.take(10))
        "${JOURS[d.dayOfWeek.value]} ${d.dayOfMonth} ${MOIS[d.monthValue]}"
    } catch (e: Exception) {
        iso
    }

    fun libelleNature(source: String): String = when (source) {
        "rendez_vous" -> "Rendez-vous"
        "edt" -> "Cours"
        "calendrier" -> "Calendrier de l'établissement"
        "sorties" -> "Sortie"
        "echeances" -> "Échéance"
        "semaine_etablissement" -> "Semaine de l'établissement"
        "partages" -> "Agenda partagé"
        else -> "Événement"
    }

    fun libelleReponse(code: String?): String? = when (code) {
        "oui" -> "Vous venez"
        "non" -> "Vous ne venez pas"
        "peut_etre" -> "Peut-être"
        "en_attente" -> "Réponse attendue"
        else -> null
    }

    /** Détail de ligne : lieu, statut (annulé, clos…) et réponse du lecteur. */
    fun detailLigne(e: ElementAgenda): String = listOfNotNull(
        horaire(e).ifBlank { null },
        e.lieu?.takeIf { it.isNotBlank() },
        if (e.statut == "annule" || e.statut == "annulee") "Annulé" else null,
        libelleReponse(e.reponse),
    ).joinToString(" · ")

    /** Seuls les événements ont un détail et une invitation (`GET /agenda/evenements/{id}`). */
    fun ouvrable(e: ElementAgenda): Boolean = e.source == "evenements" && !e.id.isNullOrBlank()

    /** Réponse possible : publié, invité (une réponse existe, au moins « en attente »), pas organisateur. Le serveur refuse tout autre cas (404 ou 409). */
    fun peutRepondre(e: EvenementAgenda): Boolean = e.statut == "publie" && !e.jeSuisOrganisateur && e.maReponse != null

    fun sourcesAbsentes(v: VueAgenda): String? =
        v.sourcesIndisponibles.map { libelleNature(it.source) }.distinct().takeIf { it.isNotEmpty() }
            ?.let { "Non disponible pour le moment : ${it.joinToString(", ")}." }

    fun intentionReponse(id: String, r: ReponseAgenda) = "agenda-reponse:$id:${r.code}"
    fun intentionCoupon(id: String, choix: Int) = "agenda-coupon:$id:$choix"

    // ----- Cahier : à faire -----

    fun libelleType(t: String): String = when (t) {
        "a_rendre" -> "À rendre"
        "controle" -> "Contrôle"
        else -> "À faire"
    }

    fun libelleDuree(min: Int?): String? = min?.takeIf { it > 0 }?.let {
        if (it < 60) "$it min" else "${it / 60} h" + (if (it % 60 > 0) " %02d".format(it % 60) else "")
    }

    /** Une ligne de travail : matière et échéance, type, durée, état de la remise. */
    fun detailTravail(a: TravailAFaire): String = listOfNotNull(
        libelleType(a.travail.typeTravail).takeIf { a.travail.typeTravail != "a_faire" },
        libelleDuree(a.travail.dureeEstimeeMin),
        a.travail.auteur.takeIf { it.isNotBlank() },
        libelleRemise(a.remise),
    ).joinToString(" · ")

    fun libelleRemise(r: RemiseCahier?): String? = when {
        r == null -> null
        r.statut == "corrige" -> "Corrigé"
        r.enRetard -> "Rendu en retard"
        else -> "Rendu"
    }

    /** Un travail à rendre en ligne se remet sur le web (dépôt de fichiers) : l'appli n'en fait que la lecture. */
    fun remiseSurLeWeb(a: TravailAFaire): Boolean = a.travail.renduEnLigne && a.remise == null

    /** Travaux triés : non faits d'abord, puis par date. */
    fun trier(l: List<TravailAFaire>): List<TravailAFaire> = l.sortedWith(compareBy({ it.fait }, { it.travail.pourLe }, { it.travail.matiereLibelle }))

    fun intentionFait(id: String, fait: Boolean) = "cahier-fait:$id:$fait"

    // ----- EDT : changements -----

    fun libelleChangement(c: ChangementEdt): String = when (c.nature) {
        "annulation" -> "Cours annulé"
        "remplacement" -> "Cours remplacé" + (c.remplacantNom?.takeIf { it.isNotBlank() }?.let { " par $it" } ?: "")
        "changement_salle" -> "Changement de salle" + (c.nouvelleSalle?.takeIf { it.isNotBlank() }?.let { " : $it" } ?: "")
        "deplacement" -> "Cours déplacé" + (c.nouveauJour?.let { j ->
            " au ${titreJour(j)}" + (hhmm(c.nouvelleHeureDebut)?.let { " à $it" } ?: "")
        } ?: "")
        else -> "Changement"
    }

    fun detailChangement(c: ChangementEdt): String = listOfNotNull(
        "${hhmm(c.heureDebut) ?: ""}–${hhmm(c.heureFin) ?: ""}".takeIf { hhmm(c.heureDebut) != null },
        c.matiereLibelle.takeIf { it.isNotBlank() },
        c.motifPublic?.takeIf { it.isNotBlank() },
    ).joinToString(" · ")

    /** Changements à venir (jour d'aujourd'hui compris), du plus proche au plus lointain. */
    fun changementsAVenir(l: List<ChangementEdt>, aujourdhui: String): List<ChangementEdt> =
        l.filter { it.jour >= aujourdhui }.sortedWith(compareBy({ it.jour }, { it.heureDebut }))
}

suspend fun ApiClient.agenda(du: String, au: String, eleveId: String? = null): VueAgenda =
    get(
        "/agenda?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}&sources=${AgendaMobile.SOURCES}" + (eleveId?.let { "&eleve_id=${ApiClient.q(it)}" } ?: ""),
        VueAgenda.serializer(),
    )

suspend fun ApiClient.evenementAgenda(id: String): EvenementAgenda =
    get("/agenda/evenements/${ApiClient.seg(id)}", EvenementAgenda.serializer())

suspend fun ApiClient.repondreInvitation(id: String, r: ReponseAgenda, cle: String? = null): EvenementAgenda =
    post(
        "/agenda/evenements/${ApiClient.seg(id)}/reponse",
        json.encodeToString(ReponseInvitationBody.serializer(), ReponseInvitationBody(r.code)),
        EvenementAgenda.serializer(),
        cle = cle,
    )

suspend fun ApiClient.repondreCoupon(id: String, choix: Int, cle: String? = null): EvenementAgenda =
    post(
        "/agenda/evenements/${ApiClient.seg(id)}/coupon",
        json.encodeToString(ReponseCouponBody.serializer(), ReponseCouponBody(choix)),
        EvenementAgenda.serializer(),
        cle = cle,
    )

suspend fun ApiClient.travauxAFaire(du: String, au: String, eleveId: String? = null): List<TravailAFaire> =
    get(
        "/cahier/agenda?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}" + (eleveId?.let { "&eleve_id=${ApiClient.q(it)}" } ?: ""),
        ListSerializer(TravailAFaire.serializer()),
    )

/** L'élève marque son travail fait ou non (la famille lit seulement : le serveur refuse son compte). */
suspend fun ApiClient.marquerTravailFait(id: String, fait: Boolean, cle: String? = null) {
    envoyerSansReponse("PUT", "/cahier/travaux/${ApiClient.seg(id)}/fait", json.encodeToString(TravailFaitBody.serializer(), TravailFaitBody(fait)), cle)
}

suspend fun ApiClient.changementsEdt(eleveId: String, du: String, au: String): List<ChangementEdt> =
    get(
        "/eleves/${ApiClient.seg(eleveId)}/edt/changements?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}",
        ListSerializer(ChangementEdt.serializer()),
    )

/** Octets d'un fichier joint à un travail : lien court (`POST /cahier/pieces/{id}/lien`) puis lecture en mémoire. */
suspend fun ApiClient.octetsPieceTravail(pieceId: String): ByteArray {
    val lien = postSansCorps("/cahier/pieces/${ApiClient.seg(pieceId)}/lien", LienPieceCahier.serializer())
    return octetsSignes(lien.url)
}
