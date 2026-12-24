package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Comptoir du CDI mobile (socle 45, BIB9) : décodage du JSON du serveur, requêtes émises, règles d'écran, droits. */
class CdiComptoirTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val jeton = "ab".repeat(32)

    @Test
    fun la_carte_identifie_l_emprunteur_et_le_jeton_voyage_dans_le_corps() = runTest {
        val s = FauxServeur(mapOf(
            "POST /cdi/comptoir/emprunteur" to ReponseHttp(200,
                """{"personne_id":"p1","nom":"Martin","prenom":"Léa","categorie":"eleve_college","max_documents":3,"en_cours":2,"en_retard":1}"""),
            "POST /cdi/comptoir/prets-en-cours" to ReponseHttp(200,
                """[{"id":"a","exemplaire_id":"x1","code_barres":"CDI1","titre":"Dune","ouvert_le":"2026-12-18T10:00:00Z","echeance":"2027-01-08","prolongations":0,"en_retard":false},
                    {"id":"b","exemplaire_id":"x2","code_barres":"CDI2","titre":null,"ouvert_le":"2026-11-26T10:00:00Z","echeance":"2026-12-10","prolongations":1,"en_retard":true,"champ_futur":1}]"""),
        ))
        val c = client(s)
        val e = c.emprunteurCdi(jeton)
        assertEquals("Léa Martin", ComptoirCdi.nomComplet(e))
        assertEquals("Élève de collège", ComptoirCdi.libelleCategorie(e.categorie))
        assertEquals("2 documents sur 3, dont 1 en retard", ComptoirCdi.libelleComptes(e))
        val prets = ComptoirCdi.pretsTries(c.pretsEnCoursCdi(jeton))
        assertEquals(listOf("b", "a"), prets.map { it.id })
        assertEquals("Document CDI2 (en retard)", ComptoirCdi.libellePret(prets[0]))
        assertEquals("à rendre le 10/12/2026 · prolongé 1 fois", ComptoirCdi.libelleEcheance(prets[0]))
        // Le jeton est dans le corps des POST, jamais dans une URL.
        assertTrue(s.recues.all { it.corps!!.contains(jeton) && !it.url.contains(jeton) })
    }

    @Test
    fun le_pret_envoie_le_motif_seulement_si_on_deroge() = runTest {
        val s = FauxServeur(mapOf(
            "POST /cdi/prets" to ReponseHttp(201,
                """{"id":"n","exemplaire_id":"x3","code_barres":"CDI3","titre":"Dune","ouvert_le":"2026-12-18T10:05:00Z","echeance":"2027-01-08","prolongations":0,"en_retard":false}"""),
        ))
        val c = client(s)
        c.ouvrirPretCdi(OuvrirPretCdiBody(jeton, "CDI3"), "k1")
        assertFalse(s.recues.last().corps!!.contains("derogation_motif"))
        c.ouvrirPretCdi(OuvrirPretCdiBody(jeton, "CDI3", "Projet de classe"), "k2")
        assertTrue(s.recues.last().corps!!.contains("\"derogation_motif\":\"Projet de classe\""))
        assertTrue(s.recues.last().corps!!.contains("\"code_barres\":\"CDI3\""))
    }

    @Test
    fun le_retour_et_la_prolongation_se_lisent_tels_que_le_serveur_les_rend() = runTest {
        val s = FauxServeur(mapOf(
            "POST /cdi/retours" to ReponseHttp(200, """{"resultat":"rendu","exemplaire_id":"x1","pret_id":"a","en_retard":true}"""),
            "POST /cdi/prets/a/prolongation" to ReponseHttp(200,
                """{"id":"a","exemplaire_id":"x1","code_barres":"CDI1","titre":"Dune","ouvert_le":"2026-12-18T10:00:00Z","echeance":"2027-01-22","prolongations":1,"en_retard":false}"""),
            "GET /cdi/exemplaires/par-code/CDI%201" to ReponseHttp(200,
                """{"id":"x1","notice_id":null,"titre":"Dune","domaine":"cdi","code_barres":"CDI 1","cote":"R HER","localisation":"Salle","etat":"bon","statut":"en_pret"}"""),
        ))
        val c = client(s)
        val r = c.retourCdi("CDI1", "k")
        assertEquals("Retour enregistré (rendu en retard).", ComptoirCdi.libelleRetour(r))
        assertEquals("Retour enregistré.", ComptoirCdi.libelleRetour(ResultatRetourCdi("rendu")))
        assertTrue(ComptoirCdi.libelleRetour(ResultatRetourCdi("anomalie")).contains("consigné"))
        assertEquals("""{"code_barres":"CDI1"}""", s.recues.last().corps)
        assertEquals("à rendre le 22/01/2027 · prolongé 1 fois", ComptoirCdi.libelleEcheance(c.prolongerPretComptoirCdi("a", "k2")))
        val x = c.exemplaireParCodeCdi("CDI 1")
        assertEquals("Prêté", ComptoirCdi.libelleStatut(x.statut))
        assertEquals("Dune", ComptoirCdi.libelleExemplaire(x))
    }

    @Test
    fun un_code_lu_est_une_carte_ou_un_exemplaire() {
        val carte = ComptoirCdi.classer("  ${jeton.uppercase()} ")
        assertTrue(carte is CodeCdi.Carte)
        assertEquals(jeton, (carte as CodeCdi.Carte).jeton)
        assertEquals("Carte(…)", carte.toString())
        assertEquals(CodeCdi.Exemplaire("CDI000012"), ComptoirCdi.classer("CDI000012"))
        assertNull(ComptoirCdi.classer(""))
        assertNull(ComptoirCdi.classer("deux mots"))
        assertNull(ComptoirCdi.classer("x".repeat(129)))
        assertNull(ComptoirCdi.classer("a\nb"))
    }

    @Test
    fun la_derogation_exige_un_motif_et_ne_se_propose_que_sur_un_refus_derogeable() {
        assertNull(ComptoirCdi.motifDerogation("ab"))
        assertNull(ComptoirCdi.motifDerogation("   "))
        assertNull(ComptoirCdi.motifDerogation("a\nb et c"))
        assertNull(ComptoirCdi.motifDerogation("x".repeat(301)))
        assertEquals("Projet de classe", ComptoirCdi.motifDerogation("  Projet de classe "))
        val retard = ErreurApi.Refus(409, "l'emprunteur a un document en retard : le rendre, ou déroger avec un motif")
        val pris = ErreurApi.Refus(409, "l'exemplaire est déjà prêté : enregistrer son retour")
        val enCours = ErreurApi.Refus(409, "déroger", code = "idempotence.en_cours")
        assertTrue(ComptoirCdi.derogationPossible(retard))
        assertFalse(ComptoirCdi.derogationPossible(pris))
        assertFalse(ComptoirCdi.derogationPossible(enCours))
        assertFalse(ComptoirCdi.derogationPossible(ErreurApi.Refus(400, "déroger")))
        assertFalse(ComptoirCdi.derogationPossible(ErreurApi.Interdit("non")))
    }

    @Test
    fun un_refus_du_serveur_se_lit_tel_quel() = runTest {
        val s = FauxServeur(mapOf("POST /cdi/prets" to ReponseHttp(409, """{"erreur":{"code":"conflit","message":"nombre maximum de documents atteint : déroger avec un motif"}}""")))
        val e = assertFailsWith<ErreurApi.Refus> { client(s).ouvrirPretCdi(OuvrirPretCdiBody(jeton, "CDI9")) }
        assertTrue(ComptoirCdi.derogationPossible(e))
    }

    @Test
    fun le_comptoir_se_montre_au_personnel_qui_peut_preter() {
        fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("cdi.preter", "etablissement"))).contient(ComptoirCdi.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cdi.lire", "etablissement"))).contient(ComptoirCdi.MODULE))
        assertFalse(Capacites.espacePour(me("eleve", "e9"), listOf(Droit("cdi.preter", "etablissement"))).contient(ComptoirCdi.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(ComptoirCdi.MODULE))
        assertEquals("/cdi/", ComptoirCdi.PREFIXE_CHEMINS)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "cdi_comptoir",
            mapOf(
                "emprunteur" to { c -> c.emprunteurCdi(jeton) },
                "prets_en_cours" to { c -> c.pretsEnCoursCdi(jeton) },
                "pret_ouvrir" to { c -> c.ouvrirPretCdi(OuvrirPretCdiBody(jeton, "CDI000003"), "k") },
                "retour" to { c -> c.retourCdi("CDI000001", "k") },
                "prolongation" to { c -> c.prolongerPretComptoirCdi("p1", "k") },
                "exemplaire_par_code" to { c -> c.exemplaireParCodeCdi("CDI000003") },
            ),
        )
    }
}
