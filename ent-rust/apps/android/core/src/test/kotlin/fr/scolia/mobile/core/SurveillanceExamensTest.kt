package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Surveillance d'examen côté personnel (socle 38, EX16 mobile). */
class SurveillanceExamensTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val surveillances = """[
      {"id":"s2","salle_epreuve_id":"se2","epreuve_id":"e2","libelle_epreuve":"Maths","salle":"B12","role":"secretaire","debut":"2027-06-02T07:00:00Z","fin":"2027-06-02T09:00:00Z"},
      {"id":"s1","salle_epreuve_id":"se1","epreuve_id":"e1","libelle_epreuve":"Français","salle":"A3","role":"surveillant","debut":"2027-06-01T07:00:00Z","fin":"2027-06-01T10:00:00Z"}]"""

    private val appel = """[
      {"candidat_id":"c2","eleve_id":"l2","nom":"Durand","prenom":"Zoé","numero_table":2,"statut":null,"arrive_le":null,"sortie_le":null,"copie_rendue":false,"mesures":["tiers_temps","salle_separee"]},
      {"candidat_id":"c1","eleve_id":"l1","nom":"Martin","prenom":"Luc","numero_table":1,"statut":"present","arrive_le":"2027-06-01T07:05:00Z","sortie_le":null,"copie_rendue":false,"mesures":[]}]"""

    @Test
    fun module_pour_le_personnel_qui_enseigne_ou_gere_les_examens() {
        val gestion = listOf(Droit("examens.session_gerer", "etablissement"))
        assertTrue(Capacites.espacePour(me("prof"), gestion).contient(MODULE_SURVEILLANCE_EXAMEN))
        assertFalse(Capacites.espacePour(me("parent"), gestion).contient(MODULE_SURVEILLANCE_EXAMEN))
        assertFalse(Capacites.espacePour(me("eleve"), gestion).contient(MODULE_SURVEILLANCE_EXAMEN))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_SURVEILLANCE_EXAMEN))
    }

    @Test
    fun lecture_des_surveillances_et_de_l_appel() = runTest {
        val s = FauxServeur(mapOf("GET /examens/mes-surveillances" to ReponseHttp(200, surveillances), "GET /examens/salles/se1/appel" to ReponseHttp(200, appel)))
        val c = client(s)
        val l = SurveillanceExamens.ordonner(c.mesSurveillancesExamen())
        assertEquals(listOf("s1", "s2"), l.map { it.id })
        assertEquals("Français · salle A3", SurveillanceExamens.titre(l[0]))
        assertEquals("Surveillant · 01/06/2027 à 09:00 à 12:00", SurveillanceExamens.detail(l[0]))
        val a = SurveillanceExamens.ordonnerAppel(c.appelSalleExamen(l[0].salleEpreuveId))
        assertEquals(listOf("c1", "c2"), a.map { it.candidatId })
        assertEquals("1 présent(s) sur 2, 0 absent(s), 1 à pointer", SurveillanceExamens.resume(a))
        assertEquals("Pas encore pointé", SurveillanceExamens.libelleStatut(a[1].statut))
        assertEquals(listOf("Tiers-temps", "Salle séparée"), a[1].mesures.map { SurveillanceExamens.libelleMesure(it) })
        assertTrue(SurveillanceExamens.peutSortir(a[0]))
        assertFalse(SurveillanceExamens.peutSortir(a[1]))
    }

    @Test
    fun controles_de_l_incident() {
        assertEquals("Décris ce qui s'est passé.", SurveillanceExamens.erreurIncident("  "))
        assertEquals("La description est trop longue.", SurveillanceExamens.erreurIncident("a".repeat(601)))
        assertNull(SurveillanceExamens.erreurIncident("Malaise d'un candidat"))
        val i = SurveillanceExamens.corpsIncident("se1", "malaise", "  Malaise ")
        assertEquals("Malaise", i.description)
        assertEquals("exa-incident:se1:malaise:Malaise", SurveillanceExamens.intentionIncident(i))
        assertEquals("exa-emargement:c1:present", SurveillanceExamens.intentionEmargement("c1", "present"))
    }

    @Test
    fun envois_au_serveur() = runTest {
        val s = FauxServeur(
            mapOf(
                "POST /examens/candidats/c1/emargement" to ReponseHttp(204, ""),
                "POST /examens/candidats/c1/sortie" to ReponseHttp(204, ""),
                "POST /examens/epreuves/e1/incidents" to ReponseHttp(201, """{"id":"i9"}"""),
            ),
        )
        val c = client(s)
        c.emargerCandidat("c1", "present", "k1")
        c.sortieCandidat("c1", copieRendue = true, abandon = false, cle = "k2")
        assertEquals("i9", c.signalerIncidentExamen("e1", SurveillanceExamens.corpsIncident("se1", "malaise", "Malaise"), "k3").id)
        assertEquals(3, s.recues.size)
        assertTrue(s.recues[0].corps!!.contains("\"statut\":\"present\""))
        assertTrue(s.recues[1].corps!!.contains("\"copie_rendue\":true"))
        assertTrue(s.recues[2].corps!!.contains("\"salle_epreuve_id\":\"se1\""))
    }
}
