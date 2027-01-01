package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertTrue

/** Périscolaire et transports (socle 43) : décodage du JSON du serveur, requêtes émises, logique d'écran. */
class PeriscolaireTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val activite = """[{"id":"a1","code":"echecs","libelle":"Club échecs","nature":"club","site_id":null,"responsable_agent_id":null,
        "places":20,"inscrits":12,"en_attente":3,"places_restantes":8,"jours":[3,1],"heure_debut":"17:00:00","heure_fin":"18:30:00",
        "du":"2026-09-01","au":"2027-06-01","tarif_centimes":1250,"etat":"ouverte","champ_futur":1}]"""

    @Test
    fun activites_decode_la_reponse_du_serveur() = runTest {
        val s = FauxServeur(mapOf("GET /periscolaire/activites" to ReponseHttp(200, activite)))
        val a = client(s).activitesPeriscolaires().single()
        assertEquals("12 sur 20 (3 en attente)", Periscolaire.phraseEffectif(a))
        assertEquals("Lundi, mercredi, de 17:00 à 18:30", Periscolaire.phraseHoraire(a))
    }

    @Test
    fun la_liste_proposee_a_l_appel_vient_du_serveur() = runTest {
        val rep = """[{"id":"p1","eleve_id":"e3","eleve_libelle":"Noé Martin","etat":"inscrit","ponctuel":true}]"""
        val s = FauxServeur(mapOf("GET /periscolaire/seances/s1/attendus" to ReponseHttp(200, rep)))
        val l = client(s).attendusSeance("s1")
        assertEquals(listOf("e3"), Periscolaire.inscritsAppeles(l).map { it.eleveId })
    }

    @Test
    fun appel_envoie_un_statut_par_inscrit_avec_la_cle() = runTest {
        val rep = """{"seance":{"id":"s1","activite_id":"a1","jour":"2026-12-01","etat":"tenue"},"presences":[{"eleve_id":"e1","statut":"present","eleve_libelle":"Léa Durand"}]}"""
        val s = FauxServeur(mapOf("POST /periscolaire/seances/s1/appel" to ReponseHttp(200, rep)))
        val corps = Periscolaire.corpsAppel(mapOf("e2" to "absent", "e1" to "present"))
        val r = client(s).faireAppelActivite("s1", corps, cle = "k1")
        assertEquals("tenue", r.seance.etat)
        val req = s.recues.single()
        assertEquals("k1", req.entetes["Idempotency-Key"])
        val l = Json.parseToJsonElement(req.corps!!).jsonObject["presences"]!!.jsonArray
        assertEquals(listOf("e1", "e2"), l.map { it.jsonObject["eleve_id"]!!.jsonPrimitive.content }, "ordre stable")
    }

    @Test
    fun seances_a_appeler_passees_ou_du_jour_sans_les_annulees() {
        fun s(id: String, j: String, e: String) = SeanceActivite(id, "a1", j, e)
        val l = Periscolaire.seancesAAppeler(
            listOf(s("1", "2026-12-01", "tenue"), s("2", "2026-12-03", "prevue"), s("3", "2026-12-02", "annulee"), s("4", "2026-12-09", "prevue")),
            "2026-12-05",
        )
        assertEquals(listOf("2", "1"), l.map { it.id })
        assertEquals("À appeler", Periscolaire.libelleEtatSeance(l[0]))
        assertEquals("Appel fait", Periscolaire.libelleEtatSeance(l[1]))
    }

    @Test
    fun statuts_de_depart_presents_sauf_appel_deja_fait_et_attente_exclue() {
        val insc = listOf(
            InscriptionActivite("i1", "e1", "inscrit", "Zoé B"),
            InscriptionActivite("i2", "e2", "inscrit", "Alice A"),
            InscriptionActivite("i3", "e3", "attente", "Marc C"),
        )
        val appel = AppelActivite(SeanceActivite("s1", "a1", "2026-12-01", "tenue"), listOf(PresenceActivite("e2", "absent")))
        val st = Periscolaire.statutsInitiaux(insc, appel)
        assertEquals(mapOf("e1" to "present", "e2" to "absent"), st)
        assertEquals(listOf("Alice A", "Zoé B"), Periscolaire.inscritsAppeles(insc).map { it.eleveLibelle })
        assertEquals("1 présent, 1 absent, 0 excusé", Periscolaire.resume(st))
    }

    @Test
    fun l_intention_depend_de_la_seance_et_des_statuts() {
        val a = Periscolaire.corpsAppel(mapOf("e1" to "present"))
        val b = Periscolaire.corpsAppel(mapOf("e1" to "absent"))
        assertEquals(Periscolaire.intention("s1", a), Periscolaire.intention("s1", Periscolaire.corpsAppel(mapOf("e1" to "present"))))
        assertNotEquals(Periscolaire.intention("s1", a), Periscolaire.intention("s1", b))
        assertNotEquals(Periscolaire.intention("s1", a), Periscolaire.intention("s2", a))
    }

    @Test
    fun montees_decode_regroupe_par_arret_et_trace_le_trajet() = runTest {
        val ligne = """[{"id":"l1","code":"l12","libelle":"Ligne 12","organisateur":"region","ferme_le":null,"abonnes":2,
            "arrets":[{"id":"r1","ordre":1,"libelle":"Mairie","heure_matin":"07:30:00","heure_soir":"17:40:00"},{"id":"r2","ordre":2,"libelle":"Collège","heure_matin":null,"heure_soir":null}]}]"""
        val montees = """[{"eleve_id":"e1","abonnement_id":"b1","arret_montee_id":"r1","arret_descente_id":"r2","eleve_libelle":"Léa Durand"}]"""
        val s = FauxServeur(mapOf(
            "GET /transports/lignes" to ReponseHttp(200, ligne),
            "GET /transports/lignes/l1/montees?jour=2026-12-07&arret_id=r1" to ReponseHttp(200, montees),
        ))
        val c = client(s)
        val l = c.lignesTransport().single()
        val m = c.monteesTransport("l1", "2026-12-07", "r1")
        assertEquals("Mairie → Collège", Periscolaire.trajet(m[0], l))
        assertEquals("07:30", Periscolaire.heureCourte(l.arrets[0].heureMatin))
        assertEquals("", Periscolaire.heureCourte(l.arrets[1].heureMatin))
        val g = Periscolaire.parArret(m, l)
        assertEquals(1, g.size)
        assertEquals("Mairie", g[0].first.libelle)
    }

    @Test
    fun modules_selon_les_droits() {
        val prof = Capacites.espacePour(me("prof"), listOf(Droit("periscolaire.lire", "etablissement")))
        assertTrue(prof.contient(PeriscolaireModules.ACTIVITES))
        assertFalse(prof.contient(PeriscolaireModules.TRANSPORT))
        val cpe = Capacites.espacePour(me("cpe"), listOf(Droit("transport.lire", "etablissement"), Droit("periscolaire.gerer", "etablissement")))
        assertTrue(cpe.contient(PeriscolaireModules.ACTIVITES) && cpe.contient(PeriscolaireModules.TRANSPORT))
        assertEquals(Module.PROFIL, cpe.modules.last(), "« Mon compte » reste en dernier")
        // Élève et famille : jamais ces modules (le serveur refuserait : 403).
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(PeriscolaireModules.ACTIVITES))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(PeriscolaireModules.TRANSPORT))
    }

    @Test
    fun famille_inscription_et_libelles() {
        val a = ActiviteFamille(
            eleveId = "e", activite = ActivitePeriscolaire("a", "c", "Étude", "etude", null, 0, 0, listOf(1), "17:00:00", "18:00:00", "2026-09-01", "2027-06-30", "ouverte"),
            inscriptionId = "i", inscriptionEtat = "attente",
        )
        assertTrue(PeriscolaireFamille.inscrit(a))
        assertFalse(PeriscolaireFamille.inscrit(a.copy(inscriptionEtat = null)))
        assertEquals("Liste d'attente", PeriscolaireFamille.libelleEtat("attente"))
        assertEquals("Une place vous est proposée", PeriscolaireFamille.libelleEtat("proposee"))
        val s = SeanceFamille("e", "Léa", "Étude", "2026-12-07", "17:00:00", "18:00:00", "annulee")
        assertEquals("Léa · Étude · 17:00–18:00 · ANNULÉE", PeriscolaireFamille.libelleSeance(s))
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(PeriscolaireModules.ACTIVITES_ENFANT))
    }

    @Test
    fun remise_libelle_et_intention() {
        val p = PersonneHabilitee("p", "Martin", "Anne", "mère")
        assertEquals("Anne Martin (mère)", PeriscolaireRemise.libelle(p))
        assertEquals("Martin (père)", PeriscolaireRemise.libelle(PersonneHabilitee("q", "Martin", null, "père")))
        assertEquals("per-remise:s:e", PeriscolaireRemise.intention("s", RemiseBody("e", "p")))
    }

    @Test
    fun perturbation_libelle() {
        assertEquals("Ligne 12 : retard d'environ 15 min (2 élèves)", PerturbationsTransport.libelle(PerturbationTransport("Ligne 12", "retard", 15, 2)))
        assertEquals("L : grève (1 élève)", PerturbationsTransport.libelle(PerturbationTransport("L", "greve", null, 1)))
    }
}
