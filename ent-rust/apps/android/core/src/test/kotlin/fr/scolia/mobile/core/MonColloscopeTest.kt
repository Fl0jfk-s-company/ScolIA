package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.io.File
import java.time.Instant
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Mon colloscope, côté étudiant de CPGE (socle 51, PBA4 mobile), et navigation par jour du colleur. */
class MonColloscopeTest {
    private val dossier = File(System.getProperty("scolia.contrat") ?: "../../../contrat/mobile", "cpge").canonicalFile
    private fun fixture(nom: String) = File(dossier, "$nom.json").readText()
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun module_pour_l_etudiant_seulement() {
        assertTrue(Capacites.espacePour(me("eleve"), emptyList()).contient(MonColloscope.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(MonColloscope.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cpge.colles", "etablissement"))).contient(MonColloscope.MODULE))
    }

    @Test
    fun la_fixture_se_decode_et_se_presente() = runTest {
        val s = FauxServeur(mapOf("GET /postbac/cpge/mon-colloscope" to ReponseHttp(200, fixture("mon_colloscope"))))
        val r = client(s).monColloscope()
        assertEquals(3, r.colles.size)
        assertEquals("Trinôme 4 avec Durand Zoé, Roy Ana", MonColloscope.trinome(r))
        assertEquals("Crédits : 60 sur 60", MonColloscope.libelleCredits(r.credits))
        val jours = MonColloscope.parJour(r.colles)
        assertEquals(listOf("2027-03-10", "2027-03-17"), jours.map { it.jour })
        assertEquals("Mercredi 10 mars", jours[0].libelle)
        assertEquals(listOf("c1", "c2"), jours[0].colles.map { it.id })
        val faite = r.colles.single { it.id == "c1" }
        assertEquals("Mathématiques · 16:00", MonColloscope.titre(faite))
        assertEquals("1 h · avec Martin Claire · salle B12", MonColloscope.detail(faite))
        assertEquals("14,5/20", MonColloscope.libelleNote(faite))
        val reportee = r.colles.single { it.id == "c2" }
        assertEquals("Reportée", MonColloscope.libelleEtat(reportee.etat))
        assertEquals("Colleur malade", MonColloscope.motif(reportee))
        assertEquals("", MonColloscope.libelleNote(reportee))
        assertEquals("45 min", MonColloscope.detail(reportee))
        assertNull(MonColloscope.motif(faite))
    }

    @Test
    fun prochaine_colle_est_la_premiere_prevue_a_venir() = runTest {
        val s = FauxServeur(mapOf("GET /postbac/cpge/mon-colloscope" to ReponseHttp(200, fixture("mon_colloscope"))))
        val r = client(s).monColloscope()
        assertEquals("c3", MonColloscope.prochaine(r.colles, Instant.parse("2027-03-11T08:00:00Z"))?.id)
        assertNull(MonColloscope.prochaine(r.colles, Instant.parse("2027-03-18T08:00:00Z")))
    }

    @Test
    fun absent_note_manquante_et_credits_non_attribues() {
        val base = MaColle("c", 1, null, null, "2027-03-10T15:00:00Z", 60, null, "faite")
        assertEquals("Absent", MonColloscope.libelleNote(base.copy(absent = true)))
        assertEquals("Pas encore notée", MonColloscope.libelleNote(base))
        assertEquals("", MonColloscope.libelleNote(base.copy(etat = "prevue", note = 12.0)), "pas de note avant la colle")
        assertEquals("Colle · 16:00", MonColloscope.titre(base))
        assertEquals("Crédits : pas encore attribués", MonColloscope.libelleCredits(null))
        assertEquals("", MonColloscope.trinome(MonColloscopeReponse()))
    }

    @Test
    fun la_date_de_depart_est_transmise_et_un_refus_remonte() = runTest {
        val s = FauxServeur(mapOf("GET /postbac/cpge/mon-colloscope?depuis=2027-01-01" to ReponseHttp(200, """{"colles":[],"camarades":[],"credits":null}""")))
        assertTrue(client(s).monColloscope("2027-01-01").colles.isEmpty())
        val refus = FauxServeur(mapOf("GET /postbac/cpge/mon-colloscope" to ReponseHttp(403, "interdit")))
        runCatching { client(refus).monColloscope() }.let { assertTrue(it.exceptionOrNull() is ErreurApi.Interdit) }
    }

    @Test
    fun navigation_par_jour_du_colleur() = runTest {
        assertEquals("2027-03-11", ColleCpge.decaler("2027-03-10", 1))
        assertEquals("2027-02-28", ColleCpge.decaler("2027-03-01", -1))
        assertEquals("illisible", ColleCpge.decaler("illisible", 1))
        assertEquals("2027-03-10", ColleCpge.aujourdhui(Instant.parse("2027-03-09T23:30:00Z")), "jour de Paris, pas UTC")
        assertEquals("Aujourd'hui", ColleCpge.libelleJour("2027-03-10", "2027-03-10"))
        assertEquals("Hier", ColleCpge.libelleJour("2027-03-09", "2027-03-10"))
        assertEquals("Demain", ColleCpge.libelleJour("2027-03-11", "2027-03-10"))
        assertEquals("Vendredi 12 mars", ColleCpge.libelleJour("2027-03-12", "2027-03-10"))
        val s = FauxServeur(mapOf("GET /postbac/cpge/colles?jour=2027-03-11" to ReponseHttp(200, "[]")))
        assertTrue(client(s).mesCollesDuJour("2027-03-11").isEmpty())
    }
}
