package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate
import java.text.Normalizer
import java.time.LocalTime

// ---------- Réservation de salles (socle 19, lot AG3) ----------
// Sources : `ent-types/src/agenda.rs`, `ent-api/src/agenda.rs`, `ent-db/src/agenda_lieux.rs`. Le serveur décide de tout
// (droits, conflits dits par date, horizon, salles non réservables). Lectures sous `/agenda` : jamais en cache hors ligne.

@Serializable
data class Salle(
    @SerialName("salle_id") val id: String,
    val libelle: String,
    val capacite: Int? = null,
    /** `toujours`, `sur_validation` ou `jamais`. */
    val mode: String = "toujours",
)

@Serializable
data class Collegue(@SerialName("user_id") val id: String, val nom: String)

@Serializable
data class ContexteSalles(
    @SerialName("peut_reserver_pour_collegue") val peutReserverPourCollegue: Boolean = false,
    val collegues: List<Collegue> = emptyList(),
    /** Propositions du référentiel ; la saisie reste libre. */
    val matieres: List<String> = emptyList(),
    val classes: List<String> = emptyList(),
)

@Serializable
data class ReservationSalle(
    val id: String,
    @SerialName("salle_id") val salleId: String,
    @SerialName("salle_libelle") val salleLibelle: String,
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    val intitule: String,
    val statut: String,
    @SerialName("demandeur_nom") val demandeurNom: String? = null,
    @SerialName("pour_nom") val pourNom: String? = null,
    @SerialName("pour_user_id") val pourUserId: String? = null,
    val matiere: String? = null,
    val classe: String? = null,
    val commentaire: String? = null,
    @SerialName("serie_id") val serieId: String? = null,
    val modifiable: Boolean = false,
    /** Demandeur ou bénéficiaire ; sinon (gestionnaire), annuler exige un motif. */
    val concerne: Boolean = false,
)

@Serializable
data class CoursSalle(
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    val classe: String,
    val matiere: String? = null,
    val professeur: String? = null,
)

@Serializable
data class PlageSalle(
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
)

@Serializable
data class PlanningSalle(
    val reservations: List<ReservationSalle> = emptyList(),
    val cours: List<CoursSalle> = emptyList(),
    val indisponibles: List<PlageSalle> = emptyList(),
)

@Serializable
data class SerieSalle(
    @SerialName("jours_semaine") val joursSemaine: List<Int>,
    @SerialName("intervalle_semaines") val intervalleSemaines: Int,
    val au: String,
)

/** Corps de `POST /agenda/reservations`. */
@Serializable
data class DemandeSalle(
    @SerialName("salle_id") val salleId: String,
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    val intitule: String,
    val matiere: String? = null,
    val classe: String? = null,
    val commentaire: String? = null,
    @SerialName("pour_user_id") val pourUserId: String? = null,
    val serie: SerieSalle? = null,
    @SerialName("confirmer_partiel") val confirmerPartiel: Boolean = false,
)

/** Corps de `POST /agenda/reservations/{id}/modifier` : un champ absent reste inchangé. */
@Serializable
data class DeplacementSalle(
    @SerialName("salle_id") val salleId: String? = null,
    val jour: String? = null,
    @SerialName("heure_debut") val heureDebut: String? = null,
    @SerialName("heure_fin") val heureFin: String? = null,
    val intitule: String? = null,
    /** `serie` : les occurrences à venir (sans changer de date). */
    val portee: String? = null,
)

@Serializable
data class OccurrenceSalle(val jour: String, val conflit: String? = null, val statut: String? = null)

@Serializable
data class RapportSalle(val ecrit: Boolean, val occurrences: List<OccurrenceSalle> = emptyList())

@Serializable
internal data class AnnulationSalleBody(val motif: String? = null, val portee: String? = null)

/** Corps de `POST /agenda/lieux/recherche`. */
@Serializable
data class RechercheSalle(
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
)

/** Une salle libre sur le créneau ; [raison] dit pourquoi une salle de classe l'est, jamais un motif d'absence. */
@Serializable
data class SalleDispo(
    @SerialName("salle_id") val id: String,
    val libelle: String,
    val capacite: Int? = null,
    val site: String? = null,
    val mode: String = "toujours",
    @SerialName("raison_libre") val raison: String? = null,
)

object Salles {
    /** Saisie du formulaire ; la forme est contrôlée ici, le reste par le serveur. */
    data class Saisie(
        val salleId: String?,
        val jour: String,
        val debut: String,
        val fin: String,
        val intitule: String,
        val matiere: String = "",
        val classe: String = "",
        val pourUserId: String? = null,
        /** 0 : une seule date ; 1 ou 2 : toutes les 1 ou 2 semaines jusqu'au [jusquau]. */
        val semaines: Int = 0,
        val jusquau: String = "",
    )

    private fun date(s: String): LocalDate? = runCatching { LocalDate.parse(s.trim()) }.getOrNull()

    private fun heure(s: String): LocalTime? = runCatching {
        val t = s.trim().replace('h', ':')
        val p = t.split(':')
        LocalTime.of(p[0].toInt(), p.getOrNull(1)?.ifEmpty { "0" }?.toInt() ?: 0)
    }.getOrNull()

    /** Message à afficher, ou `null` si la saisie peut partir. */
    fun erreur(s: Saisie): String? {
        val d = heure(s.debut)
        val f = heure(s.fin)
        val j = date(s.jour)
        return when {
            s.salleId == null -> "Choisissez la salle."
            j == null -> "Indiquez le jour (AAAA-MM-JJ)."
            d == null || f == null -> "Indiquez les heures (HH:MM)."
            !f.isAfter(d) -> "L'heure de fin doit suivre l'heure de début."
            s.intitule.isBlank() -> "Indiquez l'objet de la réservation."
            s.semaines > 0 && date(s.jusquau)?.isAfter(j) != true -> "Indiquez jusqu'à quelle date répéter."
            else -> null
        }
    }

    /** La recherche d'un créneau libre, ou `null` si le jour ou les heures ne sont pas lisibles. */
    fun recherche(jour: String, debut: String, fin: String): RechercheSalle? {
        val j = date(jour) ?: return null
        val d = heure(debut) ?: return null
        val f = heure(fin) ?: return null
        if (!f.isAfter(d)) return null
        return RechercheSalle(j.toString(), "%02d:%02d:00".format(d.hour, d.minute), "%02d:%02d:00".format(f.hour, f.minute))
    }

    fun libelleDispo(s: SalleDispo): String =
        listOfNotNull(s.site, s.capacite?.let { "$it places" }, if (s.mode == "sur_validation") "sur validation" else null, s.raison)
            .joinToString(" · ")

    /** À n'appeler qu'après [erreur] == `null`. */
    fun demande(s: Saisie): DemandeSalle {
        val j = date(s.jour)!!
        return DemandeSalle(
            salleId = s.salleId!!,
            jour = j.toString(),
            heureDebut = "%02d:%02d:00".format(heure(s.debut)!!.hour, heure(s.debut)!!.minute),
            heureFin = "%02d:%02d:00".format(heure(s.fin)!!.hour, heure(s.fin)!!.minute),
            intitule = s.intitule.trim(),
            matiere = s.matiere.trim().ifEmpty { null },
            classe = s.classe.trim().ifEmpty { null },
            pourUserId = s.pourUserId,
            serie = if (s.semaines > 0) SerieSalle(listOf(j.dayOfWeek.value), s.semaines, date(s.jusquau)!!.toString()) else null,
        )
    }

    fun deplacement(s: Saisie, serie: Boolean): DeplacementSalle {
        val d = demande(s.copy(semaines = 0))
        return DeplacementSalle(d.salleId, if (serie) null else d.jour, d.heureDebut, d.heureFin, d.intitule, if (serie) "serie" else null)
    }

    /** Motif facultatif pour les siennes, obligatoire pour celle d'un autre (le serveur le revérifie). */
    fun erreurAnnulation(concerne: Boolean, motif: String): String? = when {
        !concerne && motif.isBlank() -> "Indiquez le motif : il est communiqué à la personne concernée."
        motif.trim().length > 300 -> "Le motif dépasse 300 caractères."
        else -> null
    }

    private fun sansAccent(t: String) =
        Normalizer.normalize(t.lowercase(), Normalizer.Form.NFD).replace(Regex("\\p{M}+"), "").replace('-', ' ')

    /** Les collègues dont le nom contient chaque mot cherché. */
    fun filtrerCollegues(collegues: List<Collegue>, recherche: String): List<Collegue> {
        val mots = sansAccent(recherche).split(' ').filter { it.isNotBlank() }
        return collegues.filter { c -> sansAccent(c.nom).let { n -> mots.all { it in n } } }
    }

    fun libelleStatut(s: String) = when (s) {
        "demandee" -> "En attente de validation"
        "confirmee" -> "Confirmée"
        "refusee" -> "Refusée"
        "tombee" -> "Annulée : le cours est rétabli"
        else -> "Annulée"
    }

    private fun hhmm(h: String) = h.take(5)

    fun quand(r: ReservationSalle) = "${AgendaMobile.titreJour(r.jour)} · ${hhmm(r.heureDebut)}–${hhmm(r.heureFin)}"

    /** Le compte rendu : ce qui est fait, ce qui est en conflit (dit par date). */
    fun resume(r: RapportSalle, deplacement: Boolean = false): String {
        val conflits = r.occurrences.filter { it.conflit != null }
            .joinToString(" ; ") { "${AgendaMobile.dateCourte(it.jour)} : ${it.conflit}" }
        val libres = r.occurrences.count { it.conflit == null }
        return when {
            !r.ecrit -> (if (deplacement) "Rien n'est modifié" else "Rien n'est réservé") + " : $conflits"
            deplacement -> "Réservation modifiée."
            conflits.isNotEmpty() -> "$libres dates réservées ; non réservées : $conflits"
            libres > 1 -> "$libres dates réservées."
            else -> "Salle réservée."
        }
    }

    /** Dates libres qu'on peut encore prendre quand une série en conflit n'a rien écrit. */
    fun datesLibres(r: RapportSalle): Int = if (r.ecrit) 0 else r.occurrences.count { it.conflit == null }

    /** Une occupation du jour ; [reservation] est renseignée pour une réservation. */
    data class LigneSalle(val heures: String, val titre: String, val reservation: ReservationSalle? = null)

    /** Le planning d'un jour, une ligne par occupation, dans l'ordre. */
    fun lignes(p: PlanningSalle): List<LigneSalle> {
        val cours = p.cours.map {
            LigneSalle(
                "${hhmm(it.heureDebut)}–${hhmm(it.heureFin)}",
                listOfNotNull("Cours", it.matiere?.ifBlank { null }, it.classe.ifBlank { null }, it.professeur).joinToString(" · "),
            )
        }
        val reservations = p.reservations.map {
            LigneSalle(
                "${hhmm(it.heureDebut)}–${hhmm(it.heureFin)}",
                listOfNotNull(it.intitule, it.pourNom ?: it.demandeurNom, it.classe).joinToString(" · "),
                it,
            )
        }
        val indisponibles = p.indisponibles.map { LigneSalle("${hhmm(it.heureDebut)}–${hhmm(it.heureFin)}", "Indisponible") }
        return (cours + reservations + indisponibles).sortedBy { it.heures }
    }
}

suspend fun ApiClient.sallesLibres(r: RechercheSalle): List<SalleDispo> =
    post("/agenda/lieux/recherche", json.encodeToString(RechercheSalle.serializer(), r), ListSerializer(SalleDispo.serializer()))

suspend fun ApiClient.salles(): List<Salle> = get("/agenda/lieux", ListSerializer(Salle.serializer()))

suspend fun ApiClient.contexteSalles(): ContexteSalles = get("/agenda/lieux/contexte", ContexteSalles.serializer())

suspend fun ApiClient.planningSalle(id: String, jour: String): PlanningSalle =
    get("/agenda/lieux/${ApiClient.seg(id)}/planning?du=${ApiClient.q(jour)}&au=${ApiClient.q(jour)}", PlanningSalle.serializer())

suspend fun ApiClient.mesReservations(du: String, au: String): List<ReservationSalle> =
    get("/agenda/reservations?du=${ApiClient.q(du)}&au=${ApiClient.q(au)}", ListSerializer(ReservationSalle.serializer()))

suspend fun ApiClient.reserverSalle(d: DemandeSalle, cle: String? = null): RapportSalle =
    post("/agenda/reservations", json.encodeToString(DemandeSalle.serializer(), d), RapportSalle.serializer(), cle = cle)

suspend fun ApiClient.deplacerReservation(id: String, d: DeplacementSalle, cle: String? = null): RapportSalle =
    post(
        "/agenda/reservations/${ApiClient.seg(id)}/modifier",
        json.encodeToString(DeplacementSalle.serializer(), d),
        RapportSalle.serializer(),
        cle = cle,
    )

suspend fun ApiClient.annulerReservation(id: String, serie: Boolean = false, cle: String? = null, motif: String? = null) {
    envoyerSansReponse(
        "POST",
        "/agenda/reservations/${ApiClient.seg(id)}/annuler",
        json.encodeToString(AnnulationSalleBody.serializer(), AnnulationSalleBody(motif = motif?.trim()?.ifEmpty { null }, portee = if (serie) "serie" else null)),
        cle,
    )
}
