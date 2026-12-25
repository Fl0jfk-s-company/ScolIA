package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Centre d'examen mobile (socle 38, EX16) : décodage, requêtes émises, règles d'écran, droits. */
class ExamensCentreTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val t1 = TemoinPossible("u1", "Martin Claire", "direction")
    private val t2 = TemoinPossible("u2", "Durand Paul", "prof")

    private val suiviJson = """{"session_id":"s1","titre":"Bac 2027","du":"2027-06-15","au":"2027-06-20","candidats_exterieurs":4,"surveillants_convoques":12,"purgee":false,
        "epreuves":[
          {"epreuve_id":"p1","libelle":"Philosophie","debut":"2027-06-15T06:00:00Z","recu_le":"2027-06-14T14:30:00Z","coffre":"Coffre A","etape":"a_ouvrir","champ_futur":1},
          {"epreuve_id":"p2","libelle":"Histoire","debut":"2027-06-16T06:00:00Z","recu_le":"2027-06-14T14:30:00Z","coffre":null,"ouverte_le":"2027-06-16T05:45:00Z","scelles_intacts":false,"observation":"Scellé déchiré","etape":"a_remettre"},
          {"epreuve_id":"p3","libelle":"Maths","debut":"2027-06-17T06:00:00Z","etape":"a_recevoir"},
          {"epreuve_id":"p4","libelle":"SVT","debut":"2027-06-18T06:00:00Z","remis_le":"2027-06-18T11:00:00Z","nombre_copies":1,"etape":"terminee"}]}"""

    @Test
    fun le_suivi_se_decode_et_ordonne_la_chaine() = runTest {
        val s = FauxServeur(mapOf(
            "GET /examens/tableau-de-bord" to ReponseHttp(200, """{"lignes":[
              {"session_id":"s2","titre":"Brevet","nature":"interne","du":"2027-06-10","au":"2027-06-11"},
              {"session_id":"s1","titre":"Bac 2027","nature":"centre_national","du":"2027-06-15","au":"2027-06-20","problemes":["epreuve_sans_salle"]}]}"""),
            "GET /examens/centre/sessions/s1/suivi" to ReponseHttp(200, suiviJson),
        ))
        val c = client(s)
        val l = ExamensCentre.sessionsCentre(c.tableauBordExamens())
        assertEquals(listOf("s1"), l.map { it.sessionId })
        assertEquals("Bac 2027 · du 15/06/2027 au 20/06/2027", ExamensCentre.libelleSession(l[0]))
        assertEquals("Épreuve sans salle", ExamensCentre.libelleProbleme("epreuve_sans_salle"))
        val suivi = c.suiviCentreExamens("s1")
        assertEquals(listOf("ouverture", "bordereau", "reception", null), suivi.epreuves.map { ExamensCentre.prochaineAction(it) })
        assertEquals("Enveloppes à ouvrir", ExamensCentre.libelleEtape("a_ouvrir"))
        assertEquals(listOf("Sujets reçus le 14/06 à 16h30 (coffre : Coffre A)"), ExamensCentre.traces(suivi.epreuves[0]))
        assertTrue(ExamensCentre.traces(suivi.epreuves[1])[1].contains("scellés non intacts (« Scellé déchiré »)"))
        assertEquals("Copies remises le 18/06 à 13h00 : 1 copie", ExamensCentre.traces(suivi.epreuves[3]).single())
    }

    @Test
    fun la_saisie_de_l_heure_se_convertit_de_paris_en_utc() {
        assertEquals("2027-06-14T12:30:00Z", ExamensCentre.instant("2027-06-14", "14:30"))
        assertEquals("2027-01-14T13:30:00Z", ExamensCentre.instant("2027-01-14", "14h30"))
        assertEquals("2027-06-14T07:05:00Z", ExamensCentre.instant("2027-06-14", "9:05"))
        assertNull(ExamensCentre.instant("2027-06-14", "25:00"))
        assertNull(ExamensCentre.instant("demain", "10:00"))
    }

    @Test
    fun deux_temoins_distincts_au_plus() {
        val un = ExamensCentre.basculerTemoin(emptyList(), t1)
        val deux = ExamensCentre.basculerTemoin(un, t2)
        assertEquals(2, deux.size)
        assertEquals(deux, ExamensCentre.basculerTemoin(deux, TemoinPossible("u3", "Autre", "")))
        assertEquals(listOf(t2), ExamensCentre.basculerTemoin(deux, t1))
    }

    @Test
    fun les_proces_verbaux_refusent_les_saisies_incompletes() = runTest {
        val i = "2027-06-14T12:30:00Z"
        assertNull(ExamensCentre.corpsReception(i, "Coffre", listOf(t1)))
        assertNull(ExamensCentre.corpsReception(i, "Coffre", listOf(t1, t1)))
        assertNull(ExamensCentre.corpsReception(i, "  ", listOf(t1, t2)))
        assertNull(ExamensCentre.corpsReception(null, "Coffre", listOf(t1, t2)))
        assertNull(ExamensCentre.corpsReception(i, "x".repeat(81), listOf(t1, t2)))
        val r = ExamensCentre.corpsReception(i, " Coffre A ", listOf(t1, t2))!!
        assertEquals("Coffre A", r.coffre)
        // Scellés non intacts : l'observation est obligatoire ; intacts : elle est facultative.
        assertNull(ExamensCentre.corpsOuverture(i, false, "", listOf(t1, t2)))
        assertNull(ExamensCentre.corpsOuverture(i, true, "x".repeat(301), listOf(t1, t2)))
        assertNull(ExamensCentre.corpsOuverture(i, true, "", listOf(t1)))
        assertNull(ExamensCentre.corpsOuverture(i, true, "", listOf(t1, t2))!!.observation)
        assertEquals("Déchiré", ExamensCentre.corpsOuverture(i, false, " Déchiré ", listOf(t1, t2))!!.observation)
        assertNull(ExamensCentre.corpsBordereau(i, "abc", "Centre"))
        assertNull(ExamensCentre.corpsBordereau(i, "5001", "Centre"))
        assertNull(ExamensCentre.corpsBordereau(i, "10", " "))
        assertEquals(0, ExamensCentre.corpsBordereau(i, "0", "Centre")!!.nombreCopies)
        val s = FauxServeur(mapOf("POST /examens/centre/epreuves/p1/reception" to ReponseHttp(201, """{"id":"x1"}""")))
        client(s).recevoirSujetsCentre("p1", r, "k1")
        val envoye = s.recues.single().corps!!
        assertTrue(envoye.contains("\"temoin_1\":\"u1\"") && envoye.contains("\"temoin_2\":\"u2\"") && envoye.contains("\"coffre\":\"Coffre A\""))
    }

    @Test
    fun la_recherche_de_temoin_est_bornee() = runTest {
        assertEquals("a b", ExamensCentre.recherche(" a\nb "))
        assertEquals(100, ExamensCentre.recherche("x".repeat(300)).length)
        val s = FauxServeur(mapOf("GET /personnel/search?q=mar" to ReponseHttp(200, """[{"user_id":"u1","label":"Martin Claire","role":"direction","autre":1}]""")))
        assertEquals("Martin Claire", client(s).temoinsPossibles("mar").single().label)
    }

    @Test
    fun le_centre_se_montre_au_personnel_qui_gere_les_sessions() {
        fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("examens.session_gerer", "etablissement"))).contient(ExamensCentre.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("notes.lire", "mes_classes"))).contient(ExamensCentre.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(ExamensCentre.MODULE))
        assertEquals("/examens/centre/", ExamensCentre.PREFIXE_CHEMINS)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        val t = listOf(t1, t2)
        ContratModule.verifier(
            "examens_centre",
            mapOf(
                "tableau_bord" to { c -> c.tableauBordExamens() },
                "suivi" to { c -> c.suiviCentreExamens("s1") },
                "personnel_search" to { c -> c.temoinsPossibles("mar") },
                "reception" to { c -> c.recevoirSujetsCentre("p1", ExamensCentre.corpsReception("2027-06-14T12:30:00Z", "C", t)!!, "k") },
                "ouverture" to { c -> c.ouvrirEnveloppesCentre("p1", ExamensCentre.corpsOuverture("2027-06-14T12:30:00Z", true, "", t)!!, "k") },
                "bordereau" to { c -> c.remettreCopiesCentre("p1", ExamensCentre.corpsBordereau("2027-06-14T12:30:00Z", "3", "X")!!, "k") },
            ),
        )
    }
}
