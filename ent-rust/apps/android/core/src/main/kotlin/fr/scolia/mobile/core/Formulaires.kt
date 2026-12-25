package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate
import java.time.LocalTime
import java.time.format.DateTimeParseException

// ---------- Formulaires à remplir (socle 18, lots FO2 à FO3) ----------
// Sources : `ent-db/src/frm_reponse.rs` (`ARepondre`, `ReponseSaisie`, `RecuReponse`), `frm_moteur.rs` (`StructureVue`,
// `ValeurSaisie`, `controler_valeur`, `questions_visibles`), `ent-api/src/formulaires_s18.rs` (`/frm/a-repondre`,
// `/frm/{id}/eleves/{eleve_id}`, `/frm/{id}/repondre`). Le répondant est **calculé par le serveur** (titulaire
// communicant, ou élève selon l'unité du formulaire) : l'appli ne le choisit jamais. Les réponses peuvent toucher à la
// santé ou à la vie privée : jamais en cache hors ligne, jamais dans les journaux.

/** `GET /frm/a-repondre` : un formulaire publié à remplir pour un élève. */
@Serializable
data class ARepondre(
    @SerialName("formulaire_id") val formulaireId: String,
    val titre: String,
    @SerialName("eleve_id") val eleveId: String,
    val echeance: String? = null,
    @SerialName("deja_repondu") val dejaRepondu: Boolean = false,
    /** Sondage anonyme (FO4) : une participation par personne, aucune correction, réponse non reliée au nom. */
    val anonyme: Boolean = false,
)

@Serializable
data class FrmOption(val id: String, val ordre: Int = 0, val libelle: String)

@Serializable
data class FrmCondition(
    @SerialName("depend_de_question_id") val dependDeQuestionId: String,
    @SerialName("option_id") val optionId: String,
    /** `egal` ou `different`. */
    val operateur: String,
)

@Serializable
data class FrmQuestion(
    val id: String,
    val ordre: Int = 0,
    @SerialName("type") val type: String,
    val libelle: String,
    val aide: String? = null,
    val obligatoire: Boolean = false,
    @SerialName("min_nombre") val minNombre: Double? = null,
    @SerialName("max_nombre") val maxNombre: Double? = null,
    @SerialName("longueur_max") val longueurMax: Int? = null,
    @SerialName("objet_accord_code") val objetAccordCode: String? = null,
    val options: List<FrmOption> = emptyList(),
    val lignes: List<FrmOption> = emptyList(),
    val conditions: List<FrmCondition> = emptyList(),
)

@Serializable
data class FrmSection(
    val id: String,
    val ordre: Int = 0,
    val titre: String,
    val aide: String? = null,
    val questions: List<FrmQuestion> = emptyList(),
)

/** `GET /frm/{id}/eleves/{eleve_id}` : la version publiée, telle que la voit le répondant. */
@Serializable
data class FrmStructure(
    @SerialName("formulaire_id") val formulaireId: String,
    @SerialName("version_id") val versionId: String,
    val numero: Int = 1,
    val publiee: Boolean = true,
    val sections: List<FrmSection> = emptyList(),
)

@Serializable
data class FrmValeurBody(
    @SerialName("question_id") val questionId: String,
    @SerialName("option_ids") val optionIds: List<String> = emptyList(),
    val texte: String? = null,
    val nombre: Double? = null,
    /** `AAAA-MM-JJ`. */
    val date: String? = null,
    /** `HH:MM:SS` : le serveur n'accepte pas `HH:MM`. */
    val heure: String? = null,
    val confirme: Boolean? = null,
)

/** Corps de `POST /frm/{id}/repondre`. Les questions « accord » ont leur propre saisie : elles restent sur le web. */
@Serializable
data class FrmReponseBody(
    @SerialName("eleve_id") val eleveId: String,
    val valeurs: List<FrmValeurBody> = emptyList(),
)

@Serializable
data class FrmRecu(
    @SerialName("soumission_id") val soumissionId: String,
    @SerialName("version_numero") val versionNumero: Int = 1,
    @SerialName("remplace_une_reponse") val remplaceUneReponse: Boolean = false,
    /** Participation à un sondage anonyme (rien n'est renvoyé qui permette de retrouver la réponse). */
    val anonyme: Boolean = false,
)

/** Corps de `POST /frm/{id}/repondre-anonyme` : aucune référence à un élève. */
@Serializable
data class FrmReponseAnonymeBody(val valeurs: List<FrmValeurBody> = emptyList())

@Serializable
data class FrmRecuAnonyme(val enregistre: Boolean = false, val notice: String = "")

/** Ce que la personne a saisi pour une question : tout en texte (l'écran n'a pas à connaître les types du serveur). */
data class FrmSaisie(
    val texte: String = "",
    val options: Set<String> = emptySet(),
    val confirme: Boolean = false,
)

/** Logique d'écran pure (testée hors Android). Le serveur valide tout de nouveau et reste la référence. */
object Formulaires {
    /** Chemins de ce lot : aucune lecture ne doit passer par le cache hors ligne. */
    const val PREFIXE_CHEMINS = "/frm/"

    const val MESSAGE_COUPURE = "La connexion a échoué : la réponse n'est peut-être pas partie. Renvoyez-la sans la modifier (elle ne sera pas enregistrée deux fois) ou rouvrez le formulaire pour vérifier."

    private val TEXTE = setOf("texte_court", "texte_long")
    private val UN_CHOIX = setOf("choix_unique", "liste", "oui_non")
    private val PRIS_EN_CHARGE = TEXTE + UN_CHOIX + setOf("choix_multiple", "nombre", "echelle", "date", "heure", "prise_connaissance")

    /** Grilles, classements et accords (autorisations) se remplissent sur le web. */
    fun priseEnCharge(q: FrmQuestion): Boolean = q.type in PRIS_EN_CHARGE && q.objetAccordCode == null

    /** Simple texte d'information : le serveur n'y attend aucune réponse. */
    fun informationSeule(q: FrmQuestion) = q.type == "information"

    fun choixUnique(q: FrmQuestion) = q.type in UN_CHOIX
    fun choixMultiple(q: FrmQuestion) = q.type == "choix_multiple"
    fun texteLong(q: FrmQuestion) = q.type == "texte_long"
    fun numerique(q: FrmQuestion) = q.type == "nombre" || q.type == "echelle"

    fun net(s: String): String = s.replace("\r\n", "\n").replace('\r', '\n').trim()

    /** Questions affichées selon les réponses données ; même règle que le serveur (`questions_visibles`, une seule passe). */
    fun visibles(s: FrmStructure, saisies: Map<String, FrmSaisie>): Set<String> {
        val v = linkedSetOf<String>()
        for (sec in s.sections) for (q in sec.questions) {
            val ok = q.conditions.all { c ->
                val choisie = c.dependDeQuestionId in v && saisies[c.dependDeQuestionId]?.options?.contains(c.optionId) == true
                if (c.operateur == "egal") choisie else !choisie
            }
            if (ok) v += q.id
        }
        return v
    }

    fun questionsVisibles(s: FrmStructure, saisies: Map<String, FrmSaisie>): List<FrmQuestion> {
        val v = visibles(s, saisies)
        return s.sections.flatMap { it.questions }.filter { it.id in v }
    }

    /** `jj/mm/aaaa` ou `aaaa-mm-jj` (saisie d'un doigt) vers `aaaa-mm-jj` ; `null` si illisible. */
    fun dateIso(saisie: String): String? {
        val t = saisie.trim()
        return try {
            when {
                Regex("""\d{4}-\d{1,2}-\d{1,2}""").matches(t) -> t.split("-").let { LocalDate.of(it[0].toInt(), it[1].toInt(), it[2].toInt()) }
                Regex("""\d{1,2}[/.\-]\d{1,2}[/.\-]\d{4}""").matches(t) -> t.split('/', '.', '-').let { LocalDate.of(it[2].toInt(), it[1].toInt(), it[0].toInt()) }
                else -> return null
            }.toString()
        } catch (e: DateTimeParseException) {
            null
        } catch (e: java.time.DateTimeException) {
            null
        }
    }

    /** `8:30`, `08:30`, `8h30`, `8 h 30` ou `8h` vers `08:30:00` ; `null` si illisible. */
    fun heureIso(saisie: String): String? {
        val m = Regex("""(\d{1,2})\s*(?:[:hH]\s*(\d{2})?)\s*""").matchEntire(saisie.trim()) ?: return null
        return try {
            LocalTime.of(m.groupValues[1].toInt(), m.groupValues[2].ifEmpty { "0" }.toInt()).toString().let { if (it.length == 5) "$it:00" else it }
        } catch (e: java.time.DateTimeException) {
            null
        }
    }

    /** Nombre saisi avec une virgule ou un point ; `null` si illisible ou non fini. */
    fun nombre(saisie: String): Double? = saisie.trim().replace(',', '.').toDoubleOrNull()?.takeIf { it.isFinite() }

    private fun vide(q: FrmQuestion, v: FrmSaisie?): Boolean = when {
        v == null -> true
        q.type == "prise_connaissance" -> !v.confirme
        choixUnique(q) || choixMultiple(q) -> v.options.isEmpty()
        else -> net(v.texte).isEmpty()
    }

    /** Message d'erreur pour une réponse donnée ou manquante, `null` si recevable. Les questions facultatives vides passent. */
    fun erreur(q: FrmQuestion, v: FrmSaisie?): String? {
        if (!priseEnCharge(q)) return null
        if (vide(q, v)) return if (q.obligatoire) "Réponse obligatoire." else null
        val s = v!!
        return when {
            q.type in TEXTE -> {
                val plafond = q.longueurMax ?: if (q.type == "texte_court") 200 else 4000
                val n = net(s.texte).let { it.codePointCount(0, it.length) }
                if (n > plafond) "Réponse de $plafond caractères au plus." else null
            }
            numerique(q) -> {
                val n = nombre(s.texte) ?: return "Un nombre est attendu."
                when {
                    q.minNombre != null && n < q.minNombre -> "Au moins ${affiche(q.minNombre)}."
                    q.maxNombre != null && n > q.maxNombre -> "Au plus ${affiche(q.maxNombre)}."
                    q.type == "echelle" && n != Math.floor(n) -> "Un nombre entier est attendu."
                    else -> null
                }
            }
            q.type == "date" -> if (dateIso(s.texte) == null) "Date attendue, par exemple 25/12/2026." else null
            q.type == "heure" -> if (heureIso(s.texte) == null) "Heure attendue, par exemple 8:30." else null
            choixUnique(q) -> if (s.options.size != 1 || s.options.first() !in q.options.map { it.id }) "Choisissez une seule réponse." else null
            choixMultiple(q) -> if (!q.options.map { it.id }.containsAll(s.options)) "Choix inconnu." else null
            else -> null
        }
    }

    private fun affiche(d: Double): String = if (d == Math.floor(d)) d.toLong().toString() else d.toString().replace('.', ',')

    /** Erreurs des seules questions visibles, par identifiant. Vide : le formulaire peut partir. */
    fun erreurs(s: FrmStructure, saisies: Map<String, FrmSaisie>): Map<String, String> = buildMap {
        questionsVisibles(s, saisies).forEach { q -> erreur(q, saisies[q.id])?.let { put(q.id, it) } }
    }

    /**
     * Questions obligatoires et visibles que l'appli ne sait pas afficher (grille, classement, accord) : tant qu'il en
     * reste, le formulaire se termine sur le web, et l'envoi est refusé ici plutôt que par le serveur.
     */
    fun aTerminerSurLeWeb(s: FrmStructure, saisies: Map<String, FrmSaisie>, dejaRepondu: Boolean = false): List<FrmQuestion> =
        // Corriger remplace toute la réponse précédente : une réponse déjà donnée sur le web à une grille, un classement
        // ou un accord (même facultatif) serait perdue. Dans ce cas, la correction se fait sur le web.
        questionsVisibles(s, saisies).filter { !priseEnCharge(it) && !informationSeule(it) && (it.obligatoire || dejaRepondu) }

    /** Corps envoyé : seules les questions **visibles**, prises en charge et répondues (une question masquée ne part pas). */
    fun corps(eleveId: String, s: FrmStructure, saisies: Map<String, FrmSaisie>): FrmReponseBody = FrmReponseBody(
        eleveId,
        questionsVisibles(s, saisies).filter { priseEnCharge(it) && !vide(it, saisies[it.id]) }.map { q ->
            val v = saisies.getValue(q.id)
            when {
                q.type == "prise_connaissance" -> FrmValeurBody(q.id, confirme = true)
                choixUnique(q) || choixMultiple(q) ->
                    // Dans l'ordre du formulaire : la même saisie donne toujours le même corps (et la même intention).
                    FrmValeurBody(q.id, optionIds = q.options.map { it.id }.filter { it in v.options })
                numerique(q) -> FrmValeurBody(q.id, nombre = nombre(v.texte))
                q.type == "date" -> FrmValeurBody(q.id, date = dateIso(v.texte))
                q.type == "heure" -> FrmValeurBody(q.id, heure = heureIso(v.texte))
                else -> FrmValeurBody(q.id, texte = net(v.texte))
            }
        },
    )

    /** Intention d'écriture : la même réponse au même formulaire pour le même élève rejoue la même clé. */
    fun intention(formulaireId: String, corps: FrmReponseBody): String =
        "frm:$formulaireId:${corps.eleveId}:" + corps.valeurs.joinToString("\u001F") {
            "${it.questionId}=${it.optionIds.joinToString(",")}|${it.texte}|${it.nombre}|${it.date}|${it.heure}|${it.confirme}"
        }

    /** Échéance lisible (`jj/mm/aaaa`) ; une valeur inattendue est rendue sans rien afficher d'inventé. */
    fun libelleEcheance(echeance: String?): String? {
        val j = echeance?.take(10) ?: return null
        return runCatching { LocalDate.parse(j) }.getOrNull()?.let { "À rendre avant le %02d/%02d/%d".format(it.dayOfMonth, it.monthValue, it.year) }
    }

    fun libelleEtat(a: ARepondre): String = when {
        a.anonyme && a.dejaRepondu -> "Vous avez participé"
        a.anonyme -> "Sondage anonyme : à remplir"
        a.dejaRepondu -> "Déjà répondu : vous pouvez corriger"
        else -> "À remplir"
    }

    fun libelleRecu(r: FrmRecu): String = when {
        r.anonyme -> "Merci, votre participation est enregistrée. Votre réponse n'est pas reliée à votre nom."
        r.remplaceUneReponse -> "Votre réponse a été remplacée."
        else -> "Votre réponse est enregistrée. Merci."
    }

    const val NOTICE_ANONYME = "Sondage anonyme : l'établissement ne peut pas relier votre réponse à votre nom. " +
        "Vous ne pouvez participer qu'une fois. Un texte libre peut vous identifier : ne signez pas."

    /** Corps d'une participation anonyme : les mêmes valeurs, sans élève. */
    fun corpsAnonyme(corps: FrmReponseBody): FrmReponseAnonymeBody = FrmReponseAnonymeBody(corps.valeurs)
}

// ---------- Appels ----------

suspend fun ApiClient.formulairesARepondre(): List<ARepondre> =
    get("/frm/a-repondre", ListSerializer(ARepondre.serializer()))

suspend fun ApiClient.formulairePourRepondre(formulaireId: String, eleveId: String): FrmStructure =
    get("/frm/${ApiClient.seg(formulaireId)}/eleves/${ApiClient.seg(eleveId)}", FrmStructure.serializer())

/** `cle` : même clé pour la même réponse tant que l'issue est incertaine (voir `ClesIntention`). */
suspend fun ApiClient.repondreFormulaire(formulaireId: String, corps: FrmReponseBody, cle: String? = null): FrmRecu =
    post(
        "/frm/${ApiClient.seg(formulaireId)}/repondre",
        json.encodeToString(FrmReponseBody.serializer(), corps),
        FrmRecu.serializer(),
        cle = cle,
    )

/** Participation à un sondage anonyme : une seule fois, aucune clé d'intention (un second envoi est refusé par le serveur). */
suspend fun ApiClient.repondreFormulaireAnonyme(formulaireId: String, corps: FrmReponseAnonymeBody): FrmRecu {
    val r = post(
        "/frm/${ApiClient.seg(formulaireId)}/repondre-anonyme",
        json.encodeToString(FrmReponseAnonymeBody.serializer(), corps),
        FrmRecuAnonyme.serializer(),
    )
    return FrmRecu(soumissionId = "", anonyme = r.enregistre)
}
