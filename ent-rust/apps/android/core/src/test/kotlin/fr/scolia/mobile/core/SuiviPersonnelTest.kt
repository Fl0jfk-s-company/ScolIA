package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Suivi côté personnel (socle 36, SO10 mobile). */
class SuiviPersonnelTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun module_pour_le_personnel_qui_a_un_droit() {
        val droits = listOf(Droit("suivi.preoccupation.signaler", "etablissement"))
        assertTrue(Capacites.espacePour(me("prof"), droits).contient(MODULE_SUIVI_PERSONNEL))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_SUIVI_PERSONNEL))
        assertFalse(Capacites.espacePour(me("parent"), droits).contient(MODULE_SUIVI_PERSONNEL))
        assertFalse(Capacites.espacePour(me("eleve"), droits).contient(MODULE_SUIVI_PERSONNEL))
    }

    @Test
    fun controles_du_signalement_et_de_la_reponse() {
        assertEquals("Choisis l'élève concerné.", SuiviPersonnel.erreurSignalement(false, "x"))
        assertEquals("Décris ce qui t'inquiète.", SuiviPersonnel.erreurSignalement(true, "  "))
        assertEquals("Le texte est trop long.", SuiviPersonnel.erreurSignalement(true, "a".repeat(20_001)))
        assertNull(SuiviPersonnel.erreurSignalement(true, "Il pleure."))
        assertNull(SuiviPersonnel.erreurReponse("Passe me voir."))
        assertEquals("Écris ta réponse.", SuiviPersonnel.erreurReponse(" "))
        assertEquals("Choisis un motif.", SuiviPersonnel.erreurOrientation("sans_suite", null))
        assertNull(SuiviPersonnel.erreurOrientation("psy", null))
        assertNull(SuiviPersonnel.corpsOrientation("psy", "autre").motifCode)
        assertEquals("autre", SuiviPersonnel.corpsOrientation("sans_suite", "autre").motifCode)
        val c = SuiviPersonnel.corpsSignalement("e1", "direct", "psy", false, "  Texte ")
        assertEquals("Texte", c.texte)
        assertTrue(SuiviPersonnel.intention(c).startsWith("suivi-signalement:e1:psy:false:"))
    }

    @Test
    fun ordre_des_files_et_statuts() {
        val a = LigneDemande("a", "e1", "psy", false, "2026-12-10T09:00:00Z")
        val b = LigneDemande("b", "e2", "cpe", true, "2026-12-09T09:00:00Z", priseLe = "2026-12-09T10:00:00Z")
        val c = LigneDemande("c", "e3", "social", false, "2026-12-08T09:00:00Z", clotureeLe = "2026-12-09T12:00:00Z")
        assertEquals(listOf("a", "b", "c"), SuiviPersonnel.ordonnerDemandes(listOf(c, b, a)).map { it.id })
        assertEquals("À prendre", SuiviPersonnel.statutDemande(a))
        assertEquals("Prise le 09/12/2026 à 11:00", SuiviPersonnel.statutDemande(b))
        assertEquals("Terminée", SuiviPersonnel.statutDemande(c))
        assertEquals("Vie scolaire · pour un camarade", SuiviPersonnel.titreDemande(b))
        val p1 = LignePreoccupation("p1", "e1", "direct", "psy", false, "2026-12-01T08:00:00Z")
        val p2 = LignePreoccupation("p2", "e2", "appel", "protection", true, "2026-12-11T08:00:00Z")
        val p3 = LignePreoccupation("p3", "e3", "message", "social", false, "2026-12-02T08:00:00Z", orientationCode = "veille")
        assertEquals(listOf("p2", "p1", "p3"), SuiviPersonnel.ordonnerPreoccupations(listOf(p3, p1, p2)).map { it.id })
        assertTrue(SuiviPersonnel.titrePreoccupation(p2).startsWith("DANGER IMMÉDIAT"))
        assertEquals("Orientée : Cellule de veille", SuiviPersonnel.statutPreoccupation(p3))
        assertEquals("Non prise : remontée au chef d'établissement", SuiviPersonnel.statutPreoccupation(p1.copy(escalade = "chef")))
    }

    @Test
    fun agenda_et_etats_possibles() {
        val r = RdvAgenda("r1", "e1", null, "2026-12-17T10:00:00Z", "2026-12-17T10:30:00Z", "confirme")
        assertEquals("17/12/2026 à 11:00 : confirmé", SuiviPersonnel.libelleRdv(r))
        assertEquals(listOf("tenu", "absent", "annule"), SuiviPersonnel.etatsPossibles(r).map { it.first })
        assertEquals(listOf("annule"), SuiviPersonnel.etatsPossibles(r.copy(etat = "propose")).map { it.first })
        assertTrue(SuiviPersonnel.etatsPossibles(r.copy(etat = "tenu")).isEmpty())
    }

    @Test
    fun appels_au_serveur() = runTest {
        val s = FauxServeur(
            mapOf(
                "POST /suivi/preoccupations" to ReponseHttp(201, """{"id":"p9"}"""),
                "GET /suivi/demandes/file?ouvertes=true" to ReponseHttp(200, """[{"id":"d1","eleve_id":"e1","type_actuel":"psy","pour_camarade":false,"le":"2026-12-10T09:00:00Z","prise_le":null,"cloturee_le":null}]"""),
                "GET /suivi/demandes/d1" to ReponseHttp(200, """{"ligne":{"id":"d1","eleve_id":"e1","type_actuel":"psy","pour_camarade":false,"le":"2026-12-10T09:00:00Z"},"message":"Bonjour","reponses":[]}"""),
                "POST /suivi/demandes/d1/prise" to ReponseHttp(204, ""),
                "POST /suivi/demandes/d1/reponse" to ReponseHttp(204, ""),
                "POST /suivi/demandes/d1/cloture" to ReponseHttp(204, ""),
                "GET /suivi/rdv/agenda" to ReponseHttp(200, """[{"id":"r1","eleve_id":"e1","demande_id":null,"debut":"2026-12-17T10:00:00Z","fin":"2026-12-17T10:30:00Z","etat":"confirme"}]"""),
                "POST /suivi/rdv/r1/etat" to ReponseHttp(204, ""),
                "POST /suivi/preoccupations/p1/orientation" to ReponseHttp(200, """{"dossier_id":null}"""),
            ),
        )
        val c = client(s)
        assertEquals("p9", c.signalerPreoccupation(SuiviPersonnel.corpsSignalement("e1", "direct", "psy", true, "Texte"), "k1").id)
        assertEquals("d1", c.demandesAtraiter().single().id)
        assertEquals("Bonjour", c.lireDemande("d1").message)
        c.prendreDemande("d1", "k2")
        c.repondreDemande("d1", "Passe me voir", "k3")
        c.cloturerDemande("d1", "k4")
        assertEquals("r1", c.agendaSuivi().single().id)
        c.etatRdvSuivi("r1", "tenu", "k5")
        assertNull(c.orienterPreoccupation("p1", SuiviPersonnel.corpsOrientation("psy", null), "k6").dossierId)
        assertTrue(s.recues.first().corps!!.contains("\"danger_immediat\":true"))
        assertTrue(s.recues.any { it.corps?.contains("\"etat\":\"tenu\"") == true })
    }

    @Test
    fun billet_et_validation_ip_ne_se_proposent_que_quand_cela_a_un_sens() {
        val r = RdvAgenda("r", "e", null, "2027-01-04T10:00:00Z", "2027-01-04T10:30:00Z", "confirme")
        assertTrue(SuiviPersonnel.billetPossible(r))
        assertFalse(SuiviPersonnel.billetPossible(r.copy(etat = "propose")))
        val d = DossierIp("d", "e", "ip", "ouvert", 1, false)
        assertEquals(listOf("d"), SuiviPersonnel.aValider(listOf(d, d.copy(id = "v", derniereValidee = true), d.copy(id = "c", etat = "close"), d.copy(id = "z", versions = 0))).map { it.id })
        assertEquals("brouillon-preoccupation:u1", SuiviPersonnel.cleBrouillon("u1"))
    }
}
