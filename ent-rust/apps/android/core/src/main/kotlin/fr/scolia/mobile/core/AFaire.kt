package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- « À faire » (socle 29, lots P2 à P4) ----------
// Sources : `ent-types/src/afaire.rs`, routes `GET /afaire` (l'à-faire de la personne, revérifié à chaque lecture),
// `POST /afaire/{id}/apercu` puis `POST /afaire/{id}/executer` (deux gestes, confirmation explicite), `GET /afaire/files`,
// `GET /afaire/files/{code}`, `POST /afaire/{id}/prendre` et `/relacher` (la première prise gagne). Le serveur décide de tout :
// titres neutres, tri, droits. Aucun cache hors ligne ; une tâche déjà traitée répond le même texte quel que soit l'auteur.

@Serializable
data class ActionAFaire(val type: String = "lien", val libelle: String = "", val lien: String? = null)

@Serializable
data class TacheAFaire(
    val id: String,
    val nature: String = "",
    val titre: String = "",
    @SerialName("eleve_prenom") val elevePrenom: String? = null,
    val priorite: String = "a_faire",
    val etat: String = "ouverte",
    @SerialName("echeance_le") val echeanceLe: String? = null,
    val nouveau: Boolean = false,
    val action: ActionAFaire? = null,
    val annee: String? = null,
)

@Serializable
data class AFaireListe(
    val taches: List<TacheAFaire> = emptyList(),
    val compteur: Long = 0,
    val mention: String? = null,
)

@Serializable
data class ChampAction(
    val code: String,
    val libelle: String = "",
    val obligatoire: Boolean = false,
    val choix: List<String> = emptyList(),
)

@Serializable
data class ApercuAFaire(
    @SerialName("tache_id") val tacheId: String,
    val texte: String = "",
    val champs: List<ChampAction> = emptyList(),
)

@Serializable
data class ExecutionAFaire(val confirme: Boolean, val motif: String? = null, val decision: String? = null)

@Serializable
data class ResultatAFaire(val fait: Boolean = false, val message: String = "")

@Serializable
data class TuileFile(
    val code: String,
    val libelle: String = "",
    val ouvertes: Long = 0,
    @SerialName("en_retard") val enRetard: Long? = null,
    @SerialName("prises_par_moi") val prisesParMoi: Long = 0,
    @SerialName("prises_par_autres") val prisesParAutres: Long = 0,
)

@Serializable
data class MesFilesAFaire(val tuiles: List<TuileFile> = emptyList())

@Serializable
data class PriseFile(
    @SerialName("par_moi") val parMoi: Boolean = false,
    val par: String = "",
    val niveau: String = "decider",
)

@Serializable
data class TacheFile(
    val id: String,
    val titre: String = "",
    @SerialName("eleve_prenom") val elevePrenom: String? = null,
    val priorite: String = "a_faire",
    val etat: String = "ouverte",
    @SerialName("echeance_le") val echeanceLe: String? = null,
    val prises: List<PriseFile> = emptyList(),
    @SerialName("prepare_par") val preparePar: String? = null,
)

@Serializable
data class FileAFaire(
    val code: String,
    val libelle: String = "",
    @SerialName("deux_niveaux") val deuxNiveaux: Boolean = false,
    val taches: List<TacheFile> = emptyList(),
)

@Serializable
data class CorpsPriseAFaire(val niveau: String)

/** Logique d'écran pure (testée hors Android). Le serveur juge ; l'appli affiche et envoie les deux gestes. */
object AFaire {
    const val CHEMIN = "/afaire"
    const val NATURE_PIECE = "doc.deposer"
    const val MENTION_VIDE = "Rien à faire pour le moment."

    fun libellePriorite(p: String): String = when (p) {
        "bloquante" -> "Bloquant"
        "due" -> "À rendre"
        "information" -> "Pour information"
        else -> "À faire"
    }

    /** `05/03/2026` depuis un horodatage ISO ; `null` sans échéance. */
    fun echeance(iso: String?): String? =
        iso?.take(10)?.split('-')?.takeIf { it.size == 3 }?.let { "${it[2]}/${it[1]}/${it[0]}" }

    /** Ligne de détail d'une tâche : priorité, enfant concerné, échéance, « nouveau ». */
    fun detail(t: TacheAFaire): String = buildList {
        add(libellePriorite(t.priorite))
        t.elevePrenom?.takeIf { it.isNotBlank() }?.let { add(it) }
        echeance(t.echeanceLe)?.let { add("avant le $it") }
        if (t.nouveau) add("nouveau")
        if (t.etat == "en_attente") add("en attente")
    }.joinToString(" · ")

    /** Titre de la pastille : « 3 à faire », « Rien à faire ». */
    fun resume(l: AFaireListe): String = when (l.compteur) {
        0L -> MENTION_VIDE
        1L -> "1 chose à faire"
        else -> "${l.compteur} choses à faire"
    }

    /** Le serveur propose-t-il une action en deux gestes (aperçu puis confirmation) ? Un lien se lit seulement. */
    fun estCarte(t: TacheAFaire): Boolean = t.action?.type == "carte"

    /** Texte d'un lien vers un écran du propriétaire : l'appli ne l'ouvre pas (le web le fait), elle le nomme. */
    fun libelleLien(t: TacheAFaire): String? = t.action?.takeIf { it.type == "lien" }?.libelle?.takeIf { it.isNotBlank() }

    /** Un champ « décision » à choix fermés (accepte, refuse…) doit être choisi avant de confirmer. */
    fun peutConfirmer(a: ApercuAFaire, decision: String?, motif: String): Boolean =
        a.champs.all { c ->
            !c.obligatoire || when {
                c.choix.isNotEmpty() -> decision != null && decision in c.choix
                else -> motif.isNotBlank()
            }
        }

    fun execution(a: ApercuAFaire, decision: String?, motif: String): ExecutionAFaire {
        val avecChoix = a.champs.any { it.choix.isNotEmpty() }
        return ExecutionAFaire(true, motif.trim().takeIf { it.isNotEmpty() && a.champs.any { c -> c.choix.isEmpty() } }, if (avecChoix) decision else null)
    }

    // ----- Files des personnels -----

    fun resumeTuile(t: TuileFile): String = buildList {
        add(if (t.ouvertes == 1L) "1 ouverte" else "${t.ouvertes} ouvertes")
        t.enRetard?.takeIf { it > 0 }?.let { add("$it en retard") }
        if (t.prisesParMoi > 0) add("${t.prisesParMoi} pour moi")
        if (t.prisesParAutres > 0) add("${t.prisesParAutres} chez un collègue")
    }.joinToString(" · ")

    /** Qui s'en occupe : « Vous », « Camille D. », « Personne » ; la préparation d'abord pour une file à deux niveaux. */
    fun prise(t: TacheFile): String {
        val p = t.prises.firstOrNull { it.niveau == "decider" } ?: t.prises.firstOrNull()
        return buildList {
            add(if (p == null) "Personne" else if (p.parMoi) "Vous" else p.par)
            t.preparePar?.takeIf { it.isNotBlank() }?.let { add("préparée par $it") }
        }.joinToString(" · ")
    }

    fun prisParMoi(t: TacheFile): Boolean = t.prises.any { it.parMoi }

    /** On ne prend qu'une tâche ouverte que personne n'a prise ; on ne relâche que la sienne. */
    fun peutPrendre(t: TacheFile): Boolean = t.etat == "ouverte" && t.prises.isEmpty()
    fun peutRelacher(t: TacheFile): Boolean = prisParMoi(t)

    fun detailFile(t: TacheFile): String = buildList {
        add(libellePriorite(t.priorite))
        t.elevePrenom?.takeIf { it.isNotBlank() }?.let { add(it) }
        echeance(t.echeanceLe)?.let { add("avant le $it") }
        add(prise(t))
    }.joinToString(" · ")
}

// ---------- Appels ----------

suspend fun ApiClient.aFaire(): AFaireListe = get(AFaire.CHEMIN, AFaireListe.serializer())

/** `POST /afaire/{id}/apercu` : ce qui va se passer, avant tout geste. Ne modifie rien. */
suspend fun ApiClient.apercuAFaire(id: String): ApercuAFaire =
    post("${AFaire.CHEMIN}/${ApiClient.seg(id)}/apercu", "{}", ApercuAFaire.serializer())

/** `POST /afaire/{id}/executer` : confirmation explicite ; clé d'idempotence rejouée en cas de doute. */
suspend fun ApiClient.executerAFaire(id: String, corps: ExecutionAFaire, cle: String? = null): ResultatAFaire =
    post(
        "${AFaire.CHEMIN}/${ApiClient.seg(id)}/executer",
        json.encodeToString(ExecutionAFaire.serializer(), corps),
        ResultatAFaire.serializer(),
        cle = cle,
    )

suspend fun ApiClient.mesFilesAFaire(): MesFilesAFaire = get("${AFaire.CHEMIN}/files", MesFilesAFaire.serializer())

suspend fun ApiClient.fileAFaire(code: String): FileAFaire =
    get("${AFaire.CHEMIN}/files/${ApiClient.seg(code)}", FileAFaire.serializer())

/** `POST /afaire/{id}/prendre` : la première prise gagne (409 pour la seconde). */
suspend fun ApiClient.prendreAFaire(id: String, niveau: String = "decider", cle: String? = null) =
    postSansReponse(
        "${AFaire.CHEMIN}/${ApiClient.seg(id)}/prendre",
        json.encodeToString(CorpsPriseAFaire.serializer(), CorpsPriseAFaire(niveau)),
        cle,
    )

suspend fun ApiClient.relacherAFaire(id: String, cle: String? = null) =
    postSansReponse("${AFaire.CHEMIN}/${ApiClient.seg(id)}/relacher", "{}", cle)

// ---------- Module (registre) ----------

/** À faire (socle 29) : les démarches de la personne et, pour le personnel, ses files. Tous les profils. */
val MODULE_A_FAIRE = Module("A_FAIRE", "À faire", 196, "liste")

val DECLARATION_A_FAIRE = declarer(MODULE_A_FAIRE) { true }
