package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.DateTimeException
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/**
 * Mes absences (absences du personnel, socle 15, lot A12) : logique d'écran pure, testée hors Android. Aucune règle
 * métier ici : le serveur juge (droit, état, dates, chevauchements, circuit). Ce fichier ne fait que lire les saisies
 * de l'agent (`JJ/MM/AAAA`, `HH:MM`), refuser tout de suite ce que le serveur refuserait, et dire les états en clair.
 * Miroir : `AbsencesPersonnel.swift`.
 */
object AbsencesPersonnel {
    /** Mes absences : tout agent déclare la sienne, sans droit particulier ; le serveur refuse (403) qui n'a pas d'engagement en cours. */
    val MODULE_MES_ABSENCES = Module("MES_ABSENCES", "Mes absences", 131, "calendrier")

    /** Qui est absent, et la file du valideur : droits du socle 15 ; le serveur filtre (confidentialité renforcée) et refuse (403) le reste. */
    val MODULE_EQUIPE = Module("ABSENCES_EQUIPE", "Absences de l'équipe", 132, "personne")

    val DECLARATION_MES_ABSENCES: DeclarationModule = declarer(MODULE_MES_ABSENCES) { c -> c.profil == Profil.PERSONNEL }

    val DECLARATION_EQUIPE: DeclarationModule = declarer(MODULE_EQUIPE, 8) { c ->
        c.profil == Profil.PERSONNEL &&
            (c.a("personnels.absences.valider") || c.a("personnels.absences.lire_organisation") || c.a("personnels.absences.lire_nature"))
    }

    const val TEXTE_MAX = 200

    /** Fuseau d'affichage : jour de l'établissement (heure de Paris, §15 du socle 15). */
    val FUSEAU: ZoneId = ZoneId.of("Europe/Paris")

    private val JOUR_FR = DateTimeFormatter.ofPattern("dd/MM/uuuu")

    /** `05/12/2026` (ou `5/12/26` refusé : année sur quatre chiffres) → `2026-12-05` ; `null` : illisible ou inexistant. */
    fun jourDepuisSaisie(saisie: String): String? {
        val t = saisie.trim()
        val p = t.split('/')
        if (p.size != 3 || p[0].length !in 1..2 || p[1].length !in 1..2 || p[2].length != 4) return null
        if (p.any { s -> s.any { !it.isDigit() } }) return null
        return try {
            LocalDate.of(p[2].toInt(), p[1].toInt(), p[0].toInt()).toString()
        } catch (_: DateTimeException) {
            null
        }
    }

    /** `8:30`, `08h30`, `08:30` → `08:30:00` ; `null` : illisible. */
    fun heureDepuisSaisie(saisie: String): String? {
        val t = saisie.trim().lowercase().replace('h', ':')
        val p = t.split(':')
        if (p.size != 2 || p[0].length !in 1..2 || p[1].length != 2 || p.any { s -> s.any { !it.isDigit() } }) return null
        return try {
            LocalTime.of(p[0].toInt(), p[1].toInt()).toString().let { if (it.length == 5) "$it:00" else it }
        } catch (_: DateTimeException) {
            null
        }
    }

    /** Saisie d'un formulaire de déclaration, telle que tapée. */
    data class Saisie(
        val debut: String,
        val fin: String,
        val heureDebut: String = "",
        val heureFin: String = "",
        val natureCode: String? = null,
        val texteLibre: String = "",
        val finProvisoire: Boolean = false,
    )

    /** Texte tel que le serveur le recevra : une seule ligne, caractères de contrôle changés en espace. */
    fun net(s: String): String = buildString {
        s.forEach { c -> append(if (c.isISOControl()) ' ' else c) }
    }.trim()

    private fun longueur(s: String): Int = net(s).let { it.codePointCount(0, it.length) }

    /** Premier défaut de la saisie, dit simplement ; `null` : recevable (le serveur reste juge). */
    fun erreur(s: Saisie, natures: List<NatureAbsence>): String? {
        val d = jourDepuisSaisie(s.debut) ?: return "Premier jour d'absence : écrivez-le comme 05/12/2026."
        val f = jourDepuisSaisie(s.fin) ?: return "Dernier jour d'absence : écrivez-le comme 05/12/2026."
        if (f < d) return "Le dernier jour ne peut pas précéder le premier."
        val hd = s.heureDebut.isNotBlank()
        val hf = s.heureFin.isNotBlank()
        if (hd != hf) return "Indiquez les deux heures (début et fin), ou aucune pour une journée entière."
        if (hd) {
            val a = heureDepuisSaisie(s.heureDebut) ?: return "Heure de début : écrivez-la comme 08:30."
            val b = heureDepuisSaisie(s.heureFin) ?: return "Heure de fin : écrivez-la comme 12:00."
            if (d == f && b <= a) return "Le même jour, la fin doit suivre le début."
        }
        val libre = net(s.texteLibre)
        if (libre.isNotEmpty()) {
            val nature = natures.firstOrNull { it.code == s.natureCode }
            if (nature == null || !nature.texteLibrePermis) return "Pas de précision écrite pour ce motif : choisissez-en un autre ou laissez vide."
            if (longueur(libre) > TEXTE_MAX) return "Précision : $TEXTE_MAX caractères au plus."
        }
        return null
    }

    /** Corps de `POST /personnels/absences` ; suppose [erreur] nulle. */
    fun corps(s: Saisie): DeclarerAbsenceBody {
        val libre = net(s.texteLibre)
        val heures = s.heureDebut.isNotBlank() && s.heureFin.isNotBlank()
        return DeclarerAbsenceBody(
            natureCode = s.natureCode?.takeIf { it.isNotBlank() },
            debut = jourDepuisSaisie(s.debut)!!,
            fin = jourDepuisSaisie(s.fin)!!,
            heureDebut = if (heures) heureDepuisSaisie(s.heureDebut) else null,
            heureFin = if (heures) heureDepuisSaisie(s.heureFin) else null,
            texteLibre = libre.ifEmpty { null },
            finProvisoire = s.finProvisoire,
        )
    }

    /** Intention d'écriture (clé d'idempotence gardée après un échec incertain) : le même contenu, la même intention. */
    fun intention(c: DeclarerAbsenceBody): String =
        listOf("absence", c.natureCode.orEmpty(), c.debut, c.fin, c.heureDebut.orEmpty(), c.heureFin.orEmpty(), c.texteLibre.orEmpty(), c.finProvisoire)
            .joinToString("\u001F")

    fun intentionChangerFin(action: String, id: String, c: ChangerFinAbsenceBody): String =
        listOf(action, id, c.fin, c.heureFin.orEmpty()).joinToString("\u001F")

    /** Corps de prolongation ou de reprise anticipée ; `null` si la date est illisible. */
    fun corpsFin(saisie: String): ChangerFinAbsenceBody? = jourDepuisSaisie(saisie)?.let { ChangerFinAbsenceBody(fin = it) }

    /** Message après une erreur de transport : la réponse a pu se perdre **après** l'enregistrement. */
    const val MESSAGE_COUPURE =
        "La connexion a échoué : l'absence n'est peut-être pas partie. Renvoyez-la sans rien modifier (elle ne sera pas enregistrée deux fois)."

    /** La reprise anticipée ne rétablit rien d'elle-même (le serveur le signale à la direction). */
    const val AVIS_REPRISE = "Les cours déjà annulés ou confiés à un collègue le restent : demandez à la direction de les rétablir."

    fun libelleEtat(etat: String): String = when (etat) {
        "signalee" -> "Signalée par un collègue : à confirmer"
        "declaree" -> "Déclarée, en attente de la direction"
        "en_instruction" -> "En cours d'examen"
        "validee" -> "Validée"
        "refusee" -> "Refusée par la direction"
        "prise_en_compte" -> "Prise en compte"
        "decision_employeur" -> "En attente de la décision de l'employeur"
        "contestee" -> "Contestée"
        "traitee" -> "Traitée"
        "close" -> "Terminée"
        "annulee" -> "Annulée"
        else -> "État inconnu"
    }

    /** États où l'agent peut encore prolonger ou écourter (table `modifier` du serveur). */
    private val ETATS_MODIFIABLES = setOf("signalee", "declaree", "en_instruction", "validee", "prise_en_compte", "decision_employeur", "traitee")

    /** L'agent annule la sienne **avant son début** (le serveur juge l'heure : ici, simple aide d'affichage). */
    fun peutAnnuler(a: AbsencePersonnel, maintenant: Instant = Instant.now()): Boolean =
        a.etat in (ETATS_MODIFIABLES + "refusee" + "contestee") && instantOu(a.debut)?.isAfter(maintenant) == true

    fun peutChangerFin(a: AbsencePersonnel, maintenant: Instant = Instant.now()): Boolean =
        a.etat in ETATS_MODIFIABLES && instantOu(a.fin)?.isAfter(maintenant) != false

    fun peutConfirmer(a: AbsencePersonnel): Boolean = a.etat == "signalee"

    /** Absence en cours ou à venir (les autres vont dans « Passées »). */
    fun estAVenir(a: AbsencePersonnel, maintenant: Instant = Instant.now()): Boolean =
        a.etat != "annulee" && instantOu(a.fin)?.isAfter(maintenant) != false

    private fun instantOu(iso: String): Instant? = try {
        Instant.parse(iso)
    } catch (_: Exception) {
        null
    }

    /**
     * La période en clair, en jour de l'établissement. La fin du serveur est **exclusive** : une journée entière finit
     * à minuit, le lendemain ; on affiche le dernier jour réellement absent.
     * `Du 05/12/2026 au 07/12/2026`, `Le 05/12/2026`, `Le 05/12/2026, de 08:30 à 12:00`.
     */
    fun periode(a: AbsencePersonnel): String = periode(a.debut, a.fin, a.finProvisoire)

    fun periode(debut: String, fin: String, finProvisoire: Boolean = false): String {
        val d = instantOu(debut)?.atZone(FUSEAU) ?: return "Dates inconnues"
        val fFin = instantOu(fin)?.atZone(FUSEAU) ?: return "Dates inconnues"
        val jourEntier = d.toLocalTime() == LocalTime.MIDNIGHT && fFin.toLocalTime() == LocalTime.MIDNIGHT
        val dernier = if (fFin.toLocalTime() == LocalTime.MIDNIGHT) fFin.toLocalDate().minusDays(1) else fFin.toLocalDate()
        val j1 = d.toLocalDate().format(JOUR_FR)
        val j2 = dernier.format(JOUR_FR)
        val heure = DateTimeFormatter.ofPattern("HH:mm")
        val suite = if (finProvisoire) " (fin provisoire)" else ""
        return when {
            jourEntier && j1 == j2 -> "Le $j1$suite"
            jourEntier -> "Du $j1 au $j2$suite"
            d.toLocalDate() == fFin.toLocalDate() -> "Le $j1, de ${d.format(heure)} à ${fFin.format(heure)}$suite"
            else -> "Du $j1 à ${d.format(heure)} au $j2 à ${fFin.format(heure)}$suite"
        }
    }

    /** Dernier jour réellement absent, au format de saisie (pré-remplit « prolonger » / « reprendre plus tôt »). */
    fun dernierJourSaisie(a: AbsencePersonnel): String {
        val f = instantOu(a.fin)?.atZone(FUSEAU) ?: return ""
        val dernier = if (f.toLocalTime() == LocalTime.MIDNIGHT) f.toLocalDate().minusDays(1) else f.toLocalDate()
        return dernier.format(JOUR_FR)
    }

    /** Résumé court d'une absence pour une ligne de liste. */
    fun titre(a: AbsencePersonnel): String = a.natureLibelle?.takeIf { it.isNotBlank() } ?: "Absence"

    // ---------- Absences de l'équipe (direction, valideurs, vie scolaire) ----------

    const val NOTE_MAX = 1000

    /** Jour de l'établissement (Paris) au format `AAAA-MM-JJ`. */
    fun aujourdhui(maintenant: Instant = Instant.now()): String = maintenant.atZone(FUSEAU).toLocalDate().toString()

    /** Jour suivant ou précédent d'un `AAAA-MM-JJ` ; `null` si illisible. */
    fun jourDecale(iso: String, jours: Long): String? = try {
        LocalDate.parse(iso).plusDays(jours).toString()
    } catch (_: DateTimeException) {
        null
    }

    /** Le jour en clair (`lundi 07/12/2026`) pour l'en-tête de la liste. */
    fun jourLisible(iso: String): String = try {
        val d = LocalDate.parse(iso)
        val nom = d.dayOfWeek.getDisplayName(java.time.format.TextStyle.FULL, java.util.Locale.FRANCE)
        "$nom ${d.format(JOUR_FR)}"
    } catch (_: DateTimeException) {
        iso
    }

    /** Une ligne de « qui est absent » : le nom, la période, et « à confirmer » tant que l'agent n'a pas confirmé. */
    fun ligneEquipe(a: AbsenceOrganisation): String =
        (a.agentLabel?.takeIf { it.isNotBlank() } ?: "Un agent") + " · " + periode(a.debut, a.fin) + if (a.confirmee) "" else " · à confirmer"

    /** L'absence attend une décision du valideur (états `declaree` et `en_instruction`). */
    fun peutDecider(a: AbsencePersonnel): Boolean = a.etat == "declaree" || a.etat == "en_instruction"

    /** Note de refus : facultative, 1 000 caractères au plus. `null` : recevable. */
    fun erreurNote(note: String): String? {
        val n = net(note).let { it.codePointCount(0, it.length) }
        return if (n > NOTE_MAX) "Note : $NOTE_MAX caractères au plus." else null
    }

    fun noteOuNull(note: String): String? = net(note).ifEmpty { null }

    fun intentionDecision(action: String, id: String, note: String? = null): String =
        listOf(action, id, note.orEmpty()).joinToString("\u001F")
}

// ---------- Mes absences (absences du personnel, socle 15) ----------
// Source : `ent-types/src/absences_personnels.rs` (`DeclarerAbsenceBody`, `AbsenceDto`, `NatureDto`, `DeclarationDto`).

/** Une nature d'absence proposée à l'agent pour son engagement (liste courte, dans ses mots). */
@Serializable
data class NatureAbsence(
    val code: String,
    val libelle: String,
    val famille: String = "",
    /** Le texte libre est permis pour cette nature (jamais pour une nature sensible). */
    @SerialName("texte_libre_permis") val texteLibrePermis: Boolean = false,
    @SerialName("piece_attendue") val pieceAttendue: String = "",
)

/** Corps de `POST /personnels/absences` : l'agent connecté déclare sa propre absence (dates inclusives). */
@Serializable
data class DeclarerAbsenceBody(
    @SerialName("nature_code") val natureCode: String? = null,
    /** `AAAA-MM-JJ`, jour de l'établissement. */
    val debut: String,
    val fin: String,
    /** `HH:MM:SS` ; sans heures : journée entière. */
    @SerialName("heure_debut") val heureDebut: String? = null,
    @SerialName("heure_fin") val heureFin: String? = null,
    @SerialName("texte_libre") val texteLibre: String? = null,
    /** « Je prolongerai » : la fin est une estimation. */
    @SerialName("fin_provisoire") val finProvisoire: Boolean = false,
)

/** Une absence vue par l'agent lui-même (cercle RH). */
@Serializable
data class AbsencePersonnel(
    val id: String,
    @SerialName("agent_id") val agentId: String = "",
    /** Nom de l'agent (lu par la direction et les valideurs ; l'agent se reconnaît). */
    @SerialName("agent_label") val agentLabel: String? = null,
    /** `signalee`, `declaree`, `en_instruction`, `validee`, `refusee`, `annulee`… */
    val etat: String,
    val debut: String,
    val fin: String,
    @SerialName("fin_provisoire") val finProvisoire: Boolean = false,
    @SerialName("nature_code") val natureCode: String? = null,
    @SerialName("nature_libelle") val natureLibelle: String? = null,
    @SerialName("texte_libre") val texteLibre: String? = null,
    /** `interne` : la direction décide ; `externe` : l'employeur décide. */
    val decision: String = "interne",
    @SerialName("confirmee_par") val confirmeePar: String? = null,
)

/** Réponse d'une déclaration : une absence par engagement touché, et les chevauchements à confirmer. */
@Serializable
data class DeclarationAbsence(
    val absences: List<AbsencePersonnel> = emptyList(),
    val chevauchements: List<String> = emptyList(),
)

/** Corps de `POST /personnels/absences/{id}/prolonger` ou `/ecourter` : nouvelle dernière journée (inclusive). */
@Serializable
data class ChangerFinAbsenceBody(
    val fin: String,
    @SerialName("heure_fin") val heureFin: String? = null,
)

/** Corps de `POST /personnels/absences/{id}/confirmer` : l'agent confirme une absence signalée et précise la nature. */
@Serializable
data class ConfirmerAbsenceBody(
    @SerialName("nature_code") val natureCode: String? = null,
)

/** Corps des décisions (`annuler`, `valider`, `refuser`) : tous les champs sont facultatifs. */
@Serializable
data class DecisionAbsenceBody(
    @SerialName("raison_code") val raisonCode: String? = null,
    /** Note de 1 000 caractères, visible des seuls instructeurs. */
    val note: String? = null,
)

/** Une absence vue par ceux qui organisent la journée (R-AP3) : **aucune nature**, aucun motif, aucun traitement. */
@Serializable
data class AbsenceOrganisation(
    val id: String,
    @SerialName("agent_id") val agentId: String = "",
    @SerialName("agent_label") val agentLabel: String? = null,
    val debut: String,
    val fin: String,
    /** `false` : signalée seulement, à ne pas annoncer à l'extérieur (R-AP46). */
    val confirmee: Boolean = true,
)

// ---------- Mes absences (absences du personnel, socle 15) ----------

/** Natures proposées à l'agent connecté pour son engagement. */
suspend fun ApiClient.naturesAbsence(): List<NatureAbsence> =
    get("/personnels/absences/natures", ListSerializer(NatureAbsence.serializer()))

/** Mes absences (cercle RH : la nature y figure si j'ai le droit de la lire). */
suspend fun ApiClient.mesAbsencesPersonnel(): List<AbsencePersonnel> =
    get("/personnels/absences/moi", ListSerializer(AbsencePersonnel.serializer()))

/** 201 : une absence par engagement touché ; les chevauchements sont une proposition, jamais un blocage. */
suspend fun ApiClient.declarerAbsence(body: DeclarerAbsenceBody, cle: String? = null): DeclarationAbsence =
    post(
        "/personnels/absences",
        json.encodeToString(DeclarerAbsenceBody.serializer(), body),
        DeclarationAbsence.serializer(),
        cle = cle,
    )

/** « Saisie par erreur » ou « n'a pas eu lieu » : rien n'est supprimé, l'absence passe à `annulee`. */
suspend fun ApiClient.annulerAbsence(id: String, cle: String? = null): AbsencePersonnel =
    post(
        "/personnels/absences/${ApiClient.seg(id)}/annuler",
        json.encodeToString(DecisionAbsenceBody.serializer(), DecisionAbsenceBody()),
        AbsencePersonnel.serializer(),
        cle = cle,
    )

/** « Je prolonge » : nouvelle dernière journée, plus tard que l'ancienne. */
suspend fun ApiClient.prolongerAbsence(id: String, body: ChangerFinAbsenceBody, cle: String? = null): AbsencePersonnel =
    post(
        "/personnels/absences/${ApiClient.seg(id)}/prolonger",
        json.encodeToString(ChangerFinAbsenceBody.serializer(), body),
        AbsencePersonnel.serializer(),
        cle = cle,
    )

/** « Je reprends plus tôt » : nouvelle dernière journée, plus tôt que l'ancienne. */
suspend fun ApiClient.ecourterAbsence(id: String, body: ChangerFinAbsenceBody, cle: String? = null): AbsencePersonnel =
    post(
        "/personnels/absences/${ApiClient.seg(id)}/ecourter",
        json.encodeToString(ChangerFinAbsenceBody.serializer(), body),
        AbsencePersonnel.serializer(),
        cle = cle,
    )

/** L'agent confirme une absence signalée par un collègue (et peut en préciser la nature). */
suspend fun ApiClient.confirmerAbsence(id: String, body: ConfirmerAbsenceBody = ConfirmerAbsenceBody(), cle: String? = null): AbsencePersonnel =
    post(
        "/personnels/absences/${ApiClient.seg(id)}/confirmer",
        json.encodeToString(ConfirmerAbsenceBody.serializer(), body),
        AbsencePersonnel.serializer(),
        cle = cle,
    )

// ---------- Absences de l'équipe (direction, valideurs, vie scolaire : socle 15) ----------

/** Qui est absent sur la période (92 jours au plus) : aucune nature, aucun motif (R-AP3). */
suspend fun ApiClient.absencesEquipe(du: String, au: String): List<AbsenceOrganisation> =
    get("/personnels/absences/organisation?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}", ListSerializer(AbsenceOrganisation.serializer()))

/** File du valideur : absences déclarées ou en instruction (jamais la sienne, R-AP10). */
suspend fun ApiClient.absencesAValider(): List<AbsencePersonnel> =
    get("/personnels/absences/a-valider", ListSerializer(AbsencePersonnel.serializer()))

/** Valide : le traitement est celui que la nature impose ou son défaut ; le circuit externe prend en compte. */
suspend fun ApiClient.validerAbsence(id: String, cle: String? = null): AbsencePersonnel =
    post(
        "/personnels/absences/${ApiClient.seg(id)}/valider",
        json.encodeToString(DecisionAbsenceBody.serializer(), DecisionAbsenceBody()),
        AbsencePersonnel.serializer(),
        cle = cle,
    )

/** Refuse (impossible pour une nature non discrétionnaire ou quand l'employeur décide : 409 lu proprement). */
suspend fun ApiClient.refuserAbsence(id: String, note: String? = null, cle: String? = null): AbsencePersonnel =
    post(
        "/personnels/absences/${ApiClient.seg(id)}/refuser",
        json.encodeToString(DecisionAbsenceBody.serializer(), DecisionAbsenceBody(note = note)),
        AbsencePersonnel.serializer(),
        cle = cle,
    )

// ---------- Remplacements qu'on me propose (socle 15, ABP-158) ----------

@Serializable
data class SeanceARemplacer(
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    val classe: String,
    @SerialName("matiere_libelle") val matiere: String,
    val salle: String? = null,
)

@Serializable
data class Sollicitation(
    val id: String,
    val etat: String,
    @SerialName("accuse_le") val accuseLe: String? = null,
    val seance: SeanceARemplacer? = null,
    val message: String,
)

@Serializable
data class RefusSollicitationBody(@SerialName("refus_code") val refusCode: String)

object Sollicitations {
    /** Motifs légitimes codés, jamais un texte libre. */
    val MOTIFS = listOf("absent" to "Je serai absent(e)", "autre_service" to "Autre service à cette heure", "delai" to "Prévenu(e) trop tard", "autre" to "Autre raison")

    /** Ce qui attend encore un geste : une proposition ouverte, ou une désignation pas encore accusée. */
    fun aTraiter(l: List<Sollicitation>): List<Sollicitation> = l.filter { it.etat == "envoyee" || (it.etat == "designee" && it.accuseLe == null) }
}

suspend fun ApiClient.mesSollicitations(): List<Sollicitation> =
    get("/personnels/absences/mes-sollicitations", ListSerializer(Sollicitation.serializer()))

suspend fun ApiClient.accepterSollicitation(id: String, cle: String? = null) {
    postSansReponse("/personnels/absences/sollicitations/${ApiClient.seg(id)}/accepter", "{}", cle)
}

suspend fun ApiClient.refuserSollicitation(id: String, motif: String, cle: String? = null) {
    postSansReponse("/personnels/absences/sollicitations/${ApiClient.seg(id)}/refuser", json.encodeToString(RefusSollicitationBody.serializer(), RefusSollicitationBody(motif)), cle)
}

suspend fun ApiClient.accuserSollicitation(id: String, cle: String? = null) {
    postSansReponse("/personnels/absences/sollicitations/${ApiClient.seg(id)}/accuser", "{}", cle)
}
