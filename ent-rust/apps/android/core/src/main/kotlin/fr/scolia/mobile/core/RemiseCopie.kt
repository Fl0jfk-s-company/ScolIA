package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.time.LocalDate

/**
 * Rendre un travail en ligne (cahier de textes, socle 20, lot C5) : l'élève voit ses travaux « à rendre en ligne »,
 * rédige sa réponse (brouillon, puis dépôt **après confirmation** : un dépôt est horodaté, numéroté et ne se retire pas),
 * lit l'accusé de réception et le retour du professeur, et peut demander un délai. Le serveur décide de tout (clôture,
 * retard accepté, groupes, droits) ; **fichiers et photos de copie, travail en groupe et « je n'arrive pas à déposer »
 * restent sur le web** (D-003), et la famille ne lit jamais les dépôts (R-C37) : écran réservé à l'élève. Aucune donnée
 * gardée hors ligne. Miroir : `RemiseCopie.swift`.
 */
object RemiseCopie {
    val MODULE = Module("REMISE_COPIE", "Mes rendus", 162, "modifier")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.ELEVE }

    const val TEXTE_MAX = 20_000
    const val COMMENTAIRE_MAX = 2_000
    const val MESSAGE_DELAI_MAX = 1_000
    const val JOURS_AVANT = 14L
    const val JOURS_APRES = 28L

    const val MESSAGE_COUPURE = "Le dépôt n'est peut-être pas parti. Rouvrez le travail pour vérifier, ou réessayez : il ne sera pas déposé deux fois."

    /** Période de l'agenda : deux semaines passées (retards, retours) et quatre semaines à venir. */
    fun periode(aujourdhui: LocalDate): Pair<String, String> =
        aujourdhui.minusDays(JOURS_AVANT).toString() to aujourdhui.plusDays(JOURS_APRES).toString()

    /** Travaux à rendre en ligne, dans l'ordre des échéances ; les évaluations, sorties et travaux sans rendu sont écartés. */
    fun aRendre(a: AgendaRemises): List<LigneAgendaRemise> =
        a.lignes.filter { it.genre == "travail" && it.rendu == "en_ligne" }.sortedWith(compareBy({ it.jour }, { it.heure ?: "" }, { it.titre }))

    fun libelleStatut(statut: String?): String = when (statut) {
        "a_faire", null -> "À rendre"
        "rendu" -> "Rendu"
        "en_retard" -> "En retard"
        "non_rendu" -> "Non rendu"
        "dispense" -> "Dispensé"
        "excuse" -> "Excusé"
        "retour_disponible" -> "Retour disponible"
        else -> "En cours"
    }

    fun libelleEtat(etat: String): String = when (etat) {
        "aucune" -> "Rien de déposé"
        "brouillon" -> "Brouillon enregistré, pas encore déposé"
        "deposee" -> "Déposé"
        "a_refaire" -> "À refaire"
        else -> etat
    }

    fun jour(iso: String): String {
        val p = iso.take(10).split('-')
        return if (p.size == 3 && p.all { it.isNotEmpty() }) "${p[2]}/${p[1]}/${p[0]}" else iso
    }

    /** `18:00:00` → `18h00` ; illisible : rendu tel quel. */
    fun heure(h: String): String {
        val p = h.split(':')
        return if (p.size >= 2 && p[0].length == 2 && p[1].length == 2) "${p[0]}h${p[1]}" else h
    }

    /** `Mathématiques · À rendre · pour le 05/12/2026 à 18h00` (la prolongation individuelle est dite sans motif). */
    fun detail(l: LigneAgendaRemise): String =
        listOfNotNull(
            l.matiere.takeIf { it.isNotBlank() },
            libelleStatut(l.statut),
            "pour le ${jour(l.jour)}" + (l.heure?.let { " à ${heure(it)}" } ?: ""),
            if (l.echeanceProlongee) "délai accordé" else null,
        ).joinToString(" · ")

    fun echeance(r: RemiseLue): String =
        "À rendre avant le ${jour(r.echeanceJour)} à ${heure(r.echeanceHeure)}" + if (r.delaiAccorde) " (délai accordé)" else ""

    /** Dépôt : texte obligatoire côté appli (les fichiers se déposent sur le web). */
    fun erreurTexte(saisie: String): String? = when {
        saisie.isBlank() -> "Écrivez votre réponse avant de la déposer."
        saisie.trim().length > TEXTE_MAX -> "$TEXTE_MAX caractères au plus."
        else -> null
    }

    fun erreurCommentaire(saisie: String): String? = if (saisie.trim().length > COMMENTAIRE_MAX) "$COMMENTAIRE_MAX caractères au plus." else null

    fun erreurDelai(saisie: String): String? = if (saisie.trim().length > MESSAGE_DELAI_MAX) "$MESSAGE_DELAI_MAX caractères au plus." else null

    /** Corps d'un brouillon ou d'un dépôt ; `null` si le texte est invalide. Un commentaire vide n'est pas envoyé. */
    fun corps(texte: String, commentaire: String, pourDepot: Boolean): CorpsCopie? {
        if (erreurCommentaire(commentaire) != null) return null
        if (pourDepot && erreurTexte(texte) != null) return null
        if (texte.trim().length > TEXTE_MAX) return null
        return CorpsCopie(texte.trim().ifEmpty { null }, commentaire.trim().ifEmpty { null })
    }

    /** Texte repris dans le champ : le brouillon enregistré, sinon le dernier dépôt (à refaire). */
    fun texteInitial(r: RemiseLue): String = r.brouillon?.texte ?: r.depots.firstOrNull { it.courant }?.texte ?: ""

    fun commentaireInitial(r: RemiseLue): String = r.brouillon?.commentaire ?: ""

    fun confirmationDepot(r: RemiseLue): String =
        "Déposer votre réponse pour « ${r.titre} » ? Elle sera horodatée et vous recevrez un accusé de réception." +
            if (r.nbDepots > 0) " Ce dépôt remplacera le précédent (le professeur voit le dernier)." + avertissementFichiers(r) else ""

    private fun avertissementFichiers(r: RemiseLue): String {
        val n = r.depots.firstOrNull { it.courant }?.nbFichiers ?: 0
        return if (n > 0) " Le dépôt actuel comporte $n fichier(s) déposé(s) sur le site : ils ne seront pas repris, seul votre texte sera envoyé." else ""
    }

    /** Un brouillon n'a de sens qu'avant le dépôt, ou quand le professeur demande de refaire le travail. */
    fun brouillonPossible(r: RemiseLue): Boolean = r.etat == "aucune" || r.etat == "brouillon" || r.etat == "a_refaire"

    /** Famille de clés d'idempotence : une nouvelle action sur ce travail remplace les clés des précédentes. */
    fun famille(travailId: String) = "copie:$travailId:"

    /** Accusé de réception en clair : `Dépôt n° 1 reçu le 05/12/2026 à 17h42` (+ « en retard »). */
    fun accuse(a: AccuseCopie): String =
        "Dépôt n° ${a.numero} reçu le ${jour(a.recuJour)} à ${heure(a.recuHeure)}" + if (a.enRetard) " (en retard)" else ""

    /** Note du retour : la valeur seulement si le professeur l'a choisie ; un statut n'est jamais converti en « 0 / 20 ». */
    fun note(r: RetourCopie): String? = when {
        r.noteStatut != null -> when (r.noteStatut) {
            "absent" -> "Absent"
            "dispense" -> "Dispensé"
            "a_rattraper" -> "À rattraper"
            "non_note" -> "Non noté"
            "non_rendu" -> "Non rendu"
            "annule" -> "Annulé"
            else -> null
        }
        r.noteValeur != null -> "${nombre(r.noteValeur)}${r.noteSur?.let { " / ${nombre(it)}" } ?: ""}"
        else -> null
    }

    private fun nombre(v: Double): String =
        if (v % 1.0 == 0.0) v.toLong().toString() else "%.2f".format(java.util.Locale.FRANCE, v).trimEnd('0').trimEnd(',')

    fun libelleNiveau(n: String?): String = when (n) {
        "non_atteint" -> "Non atteint"
        "partiel" -> "Partiellement atteint"
        "atteint" -> "Atteint"
        "depasse" -> "Dépassé"
        else -> "Non évalué"
    }

    fun libelleDelai(d: DelaiCopie): String = when (d.etat) {
        "ouverte" -> "Demande de délai envoyée, en attente de réponse."
        "acceptee" -> "Délai accordé."
        "refusee" -> "Demande de délai refusée."
        else -> "Demande de délai : ${d.etat}."
    }

    fun intentionDepot(id: String, c: CorpsCopie) = "copie-depot:$id:${c.texte ?: ""}|${c.commentaire ?: ""}"
    fun intentionBrouillon(id: String, c: CorpsCopie) = "copie-brouillon:$id:${c.texte ?: ""}|${c.commentaire ?: ""}"
    fun intentionDelai(id: String, message: String) = "copie-delai:$id:${message.trim()}"
}

// ---------- Rendre un travail (cahier de textes, socle 20, lot C5) ----------
// Sources : `ent-types/src/cahier_c3.rs` (agenda) et `cahier_c5.rs` (`RemiseLueDto`, `AccuseDto`, `DepotBody`, `DemandeDelaiBody`).

@Serializable
data class LigneAgendaRemise(
    val genre: String = "",
    val id: String,
    val matiere: String = "",
    val titre: String = "",
    val jour: String,
    val heure: String? = null,
    /** `aucun`, `en_ligne` ou `en_classe`. */
    val rendu: String? = null,
    val statut: String? = null,
    @SerialName("echeance_prolongee") val echeanceProlongee: Boolean = false,
)

/** `GET /cahier/c3/agenda` : seules les lignes sont lues ici. */
@Serializable
data class AgendaRemises(val lignes: List<LigneAgendaRemise> = emptyList())

@Serializable
data class AccuseCopie(
    val numero: Int = 0,
    @SerialName("recu_jour") val recuJour: String = "",
    @SerialName("recu_heure") val recuHeure: String = "",
    @SerialName("au_nom_de") val auNomDe: Boolean = false,
    @SerialName("depose_par") val deposePar: String? = null,
    @SerialName("nb_fichiers") val nbFichiers: Int = 0,
    val texte: String? = null,
    val courant: Boolean = false,
    @SerialName("en_retard") val enRetard: Boolean = false,
)

@Serializable
data class BrouillonCopie(val texte: String? = null, val commentaire: String? = null)

@Serializable
data class CritereCopie(val libelle: String = "", val niveau: String? = null)

@Serializable
data class RetourCopie(
    val modifie: Boolean = false,
    val commentaire: String = "",
    val criteres: List<CritereCopie> = emptyList(),
    @SerialName("note_valeur") val noteValeur: Double? = null,
    @SerialName("note_sur") val noteSur: Double? = null,
    @SerialName("note_statut") val noteStatut: String? = null,
)

@Serializable
data class DelaiCopie(val etat: String = "", val message: String? = null, val reponse: String? = null)

/** La situation de l'élève devant un travail à rendre. */
@Serializable
data class RemiseLue(
    @SerialName("travail_id") val travailId: String,
    val titre: String = "",
    /** `aucune`, `brouillon`, `deposee`, `a_refaire`. */
    val etat: String = "aucune",
    val statut: String? = null,
    @SerialName("echeance_jour") val echeanceJour: String = "",
    @SerialName("echeance_heure") val echeanceHeure: String = "",
    @SerialName("delai_accorde") val delaiAccorde: Boolean = false,
    @SerialName("peut_deposer") val peutDeposer: Boolean = false,
    @SerialName("raison_fermeture") val raisonFermeture: String? = null,
    @SerialName("remise_par_groupe") val remiseParGroupe: Boolean = false,
    val brouillon: BrouillonCopie? = null,
    val depots: List<AccuseCopie> = emptyList(),
    @SerialName("nb_depots") val nbDepots: Int = 0,
    val retour: RetourCopie? = null,
    @SerialName("demande_delai") val demandeDelai: DelaiCopie? = null,
)

/** Corps d'un brouillon ou d'un dépôt (sans fichier : les pièces se déposent sur le web). */
@Serializable
data class CorpsCopie(val texte: String? = null, val commentaire: String? = null)

@Serializable
data class CorpsDelai(val message: String? = null)

/** Mon agenda sur la période : les travaux à rendre en ligne s'en déduisent ([RemiseCopie.aRendre]). */
suspend fun ApiClient.agendaRemises(du: String, au: String): AgendaRemises =
    get("/cahier/c3/agenda?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}", AgendaRemises.serializer())

suspend fun ApiClient.remise(travailId: String): RemiseLue =
    get("/cahier/c5/travaux/${ApiClient.seg(travailId)}/remise", RemiseLue.serializer())

/** Enregistre le brouillon (seul le dépôt compte). */
suspend fun ApiClient.enregistrerBrouillon(travailId: String, corps: CorpsCopie, cle: String? = null): RemiseLue =
    put(
        "/cahier/c5/travaux/${ApiClient.seg(travailId)}/brouillon",
        json.encodeToString(CorpsCopie.serializer(), corps),
        RemiseLue.serializer(),
        cle = cle,
    )

/** Dépose la copie : horodatée par le serveur, accusé de réception rendu (201). */
suspend fun ApiClient.deposerCopie(travailId: String, corps: CorpsCopie, cle: String? = null): AccuseCopie =
    post(
        "/cahier/c5/travaux/${ApiClient.seg(travailId)}/depot",
        json.encodeToString(CorpsCopie.serializer(), corps),
        AccuseCopie.serializer(),
        cle = cle,
    )

/** Demande un délai supplémentaire ; le professeur répond. */
suspend fun ApiClient.demanderDelai(travailId: String, message: String, cle: String? = null): DelaiCopie =
    post(
        "/cahier/c5/travaux/${ApiClient.seg(travailId)}/delai",
        json.encodeToString(CorpsDelai.serializer(), CorpsDelai(message.trim().ifEmpty { null })),
        DelaiCopie.serializer(),
        cle = cle,
    )
