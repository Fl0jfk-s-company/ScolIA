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
    fun reprise_de_surveillance_entre_collegues() = runTest {
        val s = FauxServeur(mapOf(
            "GET /examens/echanges" to ReponseHttp(200, """[{"surveillance_id":"s9","demandeur":"Ana Roy","libelle_epreuve":"Maths","salle":"B12","role":"surveillant","debut":"2027-06-02T07:00:00Z","fin":"2027-06-02T09:00:00Z"}]"""),
            "POST /examens/surveillances/s9/reprise" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        val e = c.echangesSurveillance().single()
        assertEquals("Maths · salle B12", SurveillanceExamens.titreEchange(e))
        assertEquals("Surveillant · 02/06/2027 à 09:00 à 11:00 · proposée par Ana Roy", SurveillanceExamens.detailEchange(e))
        c.reprendreSurveillance(e.surveillanceId)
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

    private val errata = """[
      {"id":"r1","epreuve_id":"e1","libelle_epreuve":"Français","numero":1,"texte":"Question 3 : lire 12 et non 21.","publie_le":"2027-06-01T08:10:00Z","lu":true},
      {"id":"r3","epreuve_id":"e2","libelle_epreuve":"Maths","numero":1,"texte":"Exercice 2 : figure jointe.","publie_le":"2027-06-02T07:30:00Z","lu":false},
      {"id":"r2","epreuve_id":"e1","libelle_epreuve":"Français","numero":2,"texte":"Question 5 : ignorer la dernière phrase.","publie_le":"2027-06-01T08:40:00Z"}]"""

    @Test
    fun errata_recus_en_salle_les_non_lus_d_abord() = runTest {
        val s = FauxServeur(mapOf("GET /examens/mes-errata" to ReponseHttp(200, errata), "POST /examens/errata/r2/lu" to ReponseHttp(204, "")))
        val c = client(s)
        val tous = c.erratasExamen()
        assertEquals(listOf("r2", "r1"), SurveillanceExamens.erratasEpreuve(tous, "e1").map { it.id }, "non lu d'abord, puis le plus récent")
        assertEquals(2, SurveillanceExamens.nbNonLus(tous))
        assertEquals(1, SurveillanceExamens.nbNonLus(tous, "e1"))
        assertEquals("", SurveillanceExamens.libelleNonLus(0))
        assertEquals("1 erratum à lire", SurveillanceExamens.libelleNonLus(1))
        assertEquals("2 errata à lire", SurveillanceExamens.libelleNonLus(2))
        assertEquals("Erratum n° 2 · Français", SurveillanceExamens.titreErratum(tous.first { it.id == "r2" }))
        c.accuserErratum("r2", SurveillanceExamens.intentionErratumLu("r2"))
        assertEquals("exa-erratum-lu:r2", s.recues.last().entetes["Idempotency-Key"])
    }

    @Test
    fun la_banque_de_sujets_se_lit_et_rend_un_lien() = runTest {
        val s = FauxServeur(mapOf(
            "GET /examens/banque-sujets" to ReponseHttp(200, """[{"sujet_id":"s1","epreuve":"Maths","matiere":null,"session":"Brevet blanc","variante":"standard"}]"""),
            "POST /examens/banque-sujets/s1/lien" to ReponseHttp(200, """{"url":"/fichiers/x"}"""),
        ))
        val c = client(s)
        assertEquals("Maths", c.banqueSujetsExamens().single().epreuve)
        assertEquals("/fichiers/x", c.lienSujetBanque("s1", "cle").url)
    }

    @Test
    fun les_gestes_hors_ligne_restent_puis_partent_dans_l_ordre() = runTest {
        val j = JournalExamen()
        j.noter(GesteExamen("se1", "c1", "present", le = "2027-06-10T07:00:00Z"))
        j.noter(GesteExamen("se1", "c1", copie = true, le = "2027-06-10T09:00:00Z"))
        j.noter(GesteExamen("se1", "c1", "retard", le = "2027-06-10T07:10:00Z"))
        assertEquals(listOf("retard", null), j.enAttente().map { it.statut })
        val copie = JournalExamen().also { it.importer(j.exporter()) }
        assertEquals(j.enAttente(), copie.enAttente())
        val s = FauxServeur(mapOf(
            "POST /examens/candidats/c1/emargement" to ReponseHttp(204, ""),
            "POST /examens/candidats/c1/sortie" to ReponseHttp(204, ""),
        ))
        val r = client(s).envoyerGestesExamen(j, ClesIntention(), { java.time.Instant.parse("2027-06-10T09:30:00Z") })
        assertEquals(2, r.envoyes)
        assertEquals(0, r.restants)
        j.noter(GesteExamen("se1", "c2", "present", le = "2027-06-10T07:00:00Z"))
        j.noter(GesteExamen("se1", "c2", copie = true, le = "2027-06-10T09:00:00Z"))
        j.noter(GesteExamen("se1", "c2", "absent", le = "2027-06-10T09:01:00Z"))
        assertEquals(listOf("absent"), j.enAttente().map { it.statut })
    }
}
