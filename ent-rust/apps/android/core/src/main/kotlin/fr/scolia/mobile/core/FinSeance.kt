package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate

// ---------- Fin de séance du cahier de textes, côté professeur (socle 20, lot C11 ; MQ-111, MB6b) ----------
// Sources : `ent-types/src/cahier.rs` (`SeanceCahierDto`, `SeanceContenuDto`, `ContenuSeanceBody`, `CreerTravailBody`,
// `TravailCreeDto`, `ChargeJourDto`), `ent-api/src/cahier.rs` (`GET /cahier/seances`, `PUT /cahier/seances/{id}/contenu`,
// `POST /cahier/travaux`), `ent-db/src/cahier.rs` (plafonds : contenu 8000, ressources 4000, titre 200, consigne 8000,
// durée 1 à 600 minutes, échéance jamais dans le passé ni avant la séance). Le professeur remplit en trente secondes ce
// qui a été fait en classe et le travail donné ; le serveur juge les droits, la cible et le plafond de charge.
// Restent sur le web : travail à rendre en ligne (date limite, formats), pièces jointes, variantes, visa.

/** Contenu déjà renseigné d'une séance. Les pièces jointes ne sont pas lues (elles se gèrent sur le web). */
@Serializable
data class SeanceContenu(
    val id: String,
    @SerialName("seance_id") val seanceId: String,
    val auteur: String = "",
    val contenu: String = "",
    val ressources: String = "",
    val version: Int = 1,
    @SerialName("updated_at") val updatedAt: String = "",
)

/** `GET /cahier/seances` : une séance datée du professeur. `statut` : `prevue`, `annulee`… (texte du serveur). */
@Serializable
data class SeanceCahier(
    @SerialName("seance_id") val seanceId: String,
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String = "",
    @SerialName("heure_fin") val heureFin: String = "",
    @SerialName("classe_id") val classeId: String? = null,
    val classe: String = "",
    @SerialName("matiere_libelle") val matiereLibelle: String = "",
    val statut: String = "",
    val contenu: SeanceContenu? = null,
    @SerialName("nb_travaux") val nbTravaux: Long = 0,
)

/** Corps de `PUT /cahier/seances/{id}/contenu`. */
@Serializable
data class ContenuSeanceBody(val contenu: String, val ressources: String = "")

/** Corps de `POST /cahier/travaux` : le travail est rattaché à la séance (la cible et la matière en sont déduites). */
@Serializable
data class NouveauTravailBody(
    @SerialName("seance_id") val seanceId: String,
    @SerialName("type_travail") val typeTravail: String,
    val titre: String,
    val consigne: String,
    @SerialName("pour_le") val pourLe: String,
    @SerialName("duree_estimee_min") val dureeEstimeeMin: Int? = null,
)

@Serializable
data class TravailDonne(
    val id: String,
    @SerialName("seance_id") val seanceId: String? = null,
    val cible: String = "",
    @SerialName("matiere_libelle") val matiereLibelle: String = "",
    @SerialName("type_travail") val typeTravail: String = "a_faire",
    val titre: String,
    val consigne: String = "",
    @SerialName("donne_le") val donneLe: String = "",
    @SerialName("pour_le") val pourLe: String = "",
    @SerialName("duree_estimee_min") val dureeEstimeeMin: Int? = null,
)

/** Charge de travail du jour d'échéance pour la classe, calculée **avec** le travail qui vient d'être donné. */
@Serializable
data class ChargeJour(
    val jour: String,
    val minutes: Int = 0,
    @SerialName("nb_travaux") val nbTravaux: Int = 0,
    @SerialName("nb_controles") val nbControles: Int = 0,
    val surcharge: Boolean = false,
)

/** Réponse de `POST /cahier/travaux` (201). */
@Serializable
data class TravailCree(val travail: TravailDonne, val charge: ChargeJour)

/** Saisie du formulaire « travail à donner » : tout en texte, l'écran n'a pas à connaître les types du serveur. */
data class SaisieTravail(
    val type: String = FinSeance.A_FAIRE,
    val titre: String = "",
    val consigne: String = "",
    val pourLe: String = "",
    val duree: String = "",
)

/** Logique d'écran pure (testée hors Android). Le serveur valide tout de nouveau et reste la référence. */
object FinSeance {
    const val A_FAIRE = "a_faire"
    const val CONTROLE = "controle"

    /** Plafonds du serveur (`ent-db/src/cahier.rs`). */
    const val MAX_CONTENU = 8000
    const val MAX_RESSOURCES = 4000
    const val MAX_TITRE = 200
    const val MAX_CONSIGNE = 8000

    /** Le cahier contient la vie privée des élèves (aides, aménagements) : jamais de lecture ni d'écriture en cache hors ligne. */
    const val PREFIXE_CHEMINS = "/cahier/"

    const val MESSAGE_COUPURE = "La connexion a échoué : l'envoi n'est peut-être pas parti. Renvoyez sans rien modifier (rien ne sera enregistré deux fois) ou rouvrez la séance pour vérifier."

    fun net(s: String): String = s.replace("\r\n", "\n").replace('\r', '\n').trim()

    private fun longueur(s: String) = s.codePointCount(0, s.length)

    /** Types proposés sur mobile : le travail à rendre en ligne (date limite, formats) se prépare sur le web. */
    val TYPES: List<Pair<String, String>> = listOf(A_FAIRE to "À faire", CONTROLE to "Contrôle annoncé")

    fun libelleType(code: String): String = when (code) {
        A_FAIRE -> "À faire"
        CONTROLE -> "Contrôle annoncé"
        "a_rendre" -> "À rendre en ligne"
        else -> code
    }

    /** `08:00:00` → `08h00` ; une valeur inattendue est rendue telle quelle. */
    fun heure(h: String): String {
        val m = Regex("""(\d{2}):(\d{2})(?::\d{2})?""").matchEntire(h.trim()) ?: return h
        return "${m.groupValues[1]}h${m.groupValues[2]}"
    }

    fun creneau(s: SeanceCahier): String = "${heure(s.heureDebut)} – ${heure(s.heureFin)}"

    fun annulee(s: SeanceCahier) = s.statut == "annulee"

    /** Le serveur refuse toute saisie sur une séance annulée. */
    fun saisissable(s: SeanceCahier) = !annulee(s)

    fun titreSeance(s: SeanceCahier): String =
        listOf(s.classe, s.matiereLibelle).filter { it.isNotBlank() }.joinToString(" · ").ifEmpty { "Séance" }

    /** Ligne d'état : ce qui reste à faire, dit simplement. */
    fun etat(s: SeanceCahier): String = when {
        annulee(s) -> "Séance annulée"
        s.contenu == null && s.nbTravaux == 0L -> "À renseigner"
        s.contenu == null -> "Contenu à renseigner · ${libelleTravaux(s.nbTravaux)}"
        s.nbTravaux == 0L -> "Contenu renseigné · aucun travail donné"
        else -> "Contenu renseigné · ${libelleTravaux(s.nbTravaux)}"
    }

    fun libelleTravaux(n: Long): String = if (n <= 1) "$n travail donné" else "$n travaux donnés"

    /** Séances qui attendent encore leur contenu (pastille d'accueil). */
    fun aRenseigner(l: List<SeanceCahier>): Int = l.count { saisissable(it) && it.contenu == null }

    /** Journée : séances triées par heure, annulées en dernier. */
    fun ordonner(l: List<SeanceCahier>): List<SeanceCahier> =
        l.sortedWith(compareBy<SeanceCahier> { annulee(it) }.thenBy { it.jour }.thenBy { it.heureDebut })

    /** `jj/mm/aaaa` lisible, `aaaa-mm-jj` rendu tel quel s'il est illisible. */
    fun jourLisible(iso: String): String {
        val d = runCatching { LocalDate.parse(iso.take(10)) }.getOrNull() ?: return iso
        return "%02d/%02d/%d".format(d.dayOfMonth, d.monthValue, d.year)
    }

    // ----- Contenu -----

    fun erreurContenu(contenu: String, ressources: String): String? {
        val c = net(contenu)
        if (c.isEmpty()) return "Dites ce qui a été fait en classe."
        if (longueur(c) > MAX_CONTENU) return "Contenu de $MAX_CONTENU caractères au plus."
        if (longueur(net(ressources)) > MAX_RESSOURCES) return "Ressources de $MAX_RESSOURCES caractères au plus."
        return null
    }

    /** Rien à envoyer si le texte est identique à celui déjà enregistré. */
    fun modifie(s: SeanceCahier, contenu: String, ressources: String): Boolean =
        net(contenu) != (s.contenu?.contenu?.let(::net) ?: "") || net(ressources) != (s.contenu?.ressources?.let(::net) ?: "")

    fun corpsContenu(contenu: String, ressources: String) = ContenuSeanceBody(net(contenu), net(ressources))

    // ----- Travail à donner -----

    /**
     * Message d'erreur de la saisie, `null` si elle peut partir. `aujourdhui` et `jourSeance` : le serveur refuse une
     * échéance passée ou antérieure à la séance ; on le dit avant l'envoi plutôt qu'après.
     */
    fun erreurTravail(t: SaisieTravail, aujourdhui: LocalDate, jourSeance: String): String? {
        val titre = net(t.titre)
        if (titre.isEmpty()) return "Donnez un titre au travail."
        if (longueur(titre) > MAX_TITRE) return "Titre de $MAX_TITRE caractères au plus."
        val consigne = net(t.consigne)
        if (consigne.isEmpty()) return "Écrivez la consigne."
        if (longueur(consigne) > MAX_CONSIGNE) return "Consigne de $MAX_CONSIGNE caractères au plus."
        if (TYPES.none { it.first == t.type }) return "Choisissez le type de travail."
        val pour = Formulaires.dateIso(t.pourLe)?.let { LocalDate.parse(it) }
            ?: return "Date attendue pour le travail, par exemple 25/12/2026."
        if (pour.isBefore(aujourdhui)) return "L'échéance ne peut pas être dans le passé."
        val seance = runCatching { LocalDate.parse(jourSeance.take(10)) }.getOrNull()
        if (seance != null && pour.isBefore(seance)) return "L'échéance ne peut pas précéder la séance."
        if (t.duree.isNotBlank()) {
            val d = t.duree.trim().toIntOrNull() ?: return "Durée en minutes attendue (nombre entier)."
            if (d !in 1..600) return "Durée de 1 à 600 minutes."
        }
        return null
    }

    fun corpsTravail(seanceId: String, t: SaisieTravail) = NouveauTravailBody(
        seanceId = seanceId,
        typeTravail = t.type,
        titre = net(t.titre),
        consigne = net(t.consigne),
        pourLe = Formulaires.dateIso(t.pourLe) ?: t.pourLe,
        dureeEstimeeMin = t.duree.trim().toIntOrNull(),
    )

    /** Même séance, même travail : même clé tant que l'issue est incertaine (aucun doublon dans le cahier). */
    fun intentionTravail(c: NouveauTravailBody) =
        "cahier-travail:${c.seanceId}:${c.typeTravail}:${c.pourLe}:${c.dureeEstimeeMin ?: ""}:${c.titre}\u001F${c.consigne}"

    fun intentionContenu(seanceId: String, c: ContenuSeanceBody) = "cahier-contenu:$seanceId:${c.contenu}\u001F${c.ressources}"

    /** Message après l'envoi du travail : la charge de la classe à l'échéance, avec l'alerte de surcharge du serveur. */
    fun libelleCharge(c: ChargeJour): String {
        val travaux = if (c.nbTravaux > 1) "travaux" else "travail"
        val controles = if (c.nbControles > 0) ", ${c.nbControles} contrôle${if (c.nbControles > 1) "s" else ""}" else ""
        val base = "Le ${jourLisible(c.jour)} : ${c.minutes} min de travail, ${c.nbTravaux} $travaux$controles"
        return if (c.surcharge) "$base. Cette journée est chargée pour la classe : pensez à déplacer l'échéance." else "$base."
    }

    /** Avant l'envoi : ce que la classe a déjà ce jour-là. */
    fun libelleDejaPrevu(c: ChargeJour?): String =
        if (c == null || (c.nbTravaux == 0 && c.nbControles == 0)) "Rien n'est encore prévu pour la classe ce jour-là." else "Déjà prévu. ${libelleCharge(c)}"

    fun libelleResultatTravail(r: TravailCree) = "« ${r.travail.titre} » est ajouté au cahier de textes de ${r.travail.cible.ifBlank { "la classe" }}."

    const val RESULTAT_CONTENU = "Le contenu de la séance est enregistré."
}

// ---------- Appels ----------

/** Les séances du professeur d'un jour (`du` = `au`). Le serveur ne rend que celles dont le compte est titulaire ou remplaçant. */
suspend fun ApiClient.seancesCahier(jour: String): List<SeanceCahier> =
    get("/cahier/seances?du=${ApiClient.seg(jour)}&au=${ApiClient.seg(jour)}", ListSerializer(SeanceCahier.serializer()))

/** `cle` : même clé pour le même contenu tant que l'issue est incertaine (voir `ClesIntention`). */
suspend fun ApiClient.renseignerSeance(seanceId: String, corps: ContenuSeanceBody, cle: String? = null): SeanceContenu =
    put(
        "/cahier/seances/${ApiClient.seg(seanceId)}/contenu",
        json.encodeToString(ContenuSeanceBody.serializer(), corps),
        SeanceContenu.serializer(),
        cle = cle,
    )

/** `GET /cahier/charge` : seuls les totaux du jour servent ici. */
@Serializable
data class ChargeClasse(val jours: List<ChargeJour> = emptyList())

/** Charge de la classe le jour d'échéance, **avant** de donner le travail. `null` : rien n'est prévu ce jour-là. */
suspend fun ApiClient.chargeClasse(classeId: String, jour: String): ChargeJour? =
    get("/cahier/charge?classe_id=${ApiClient.seg(classeId)}&du=${ApiClient.seg(jour)}&au=${ApiClient.seg(jour)}", ChargeClasse.serializer())
        .jours.firstOrNull { it.jour == jour }

suspend fun ApiClient.donnerTravail(corps: NouveauTravailBody, cle: String? = null): TravailCree =
    post("/cahier/travaux", json.encodeToString(NouveauTravailBody.serializer(), corps), TravailCree.serializer(), cle = cle)

// ---------- Module (registre) ----------

/** Cahier de textes du professeur (socle 20, C11) : contenu de la séance et travail donné, en fin de cours. */
val MODULE_FIN_SEANCE = Module("FIN_SEANCE", "Fin de séance", 195, "modifier")

/** Le professeur renseigne ce qui a été fait et le travail donné ; le serveur juge la séance. */
val DECLARATION_FIN_SEANCE = declarer(MODULE_FIN_SEANCE) { c -> c.profil == Profil.PERSONNEL && c.enseigne && c.a("cahier.ecrire") }
