package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** « Famille et remise » (socle 34, S2b) : décodage, requêtes émises, règles d'écran. */
class SanteFamilleTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val vue = """{"mouvement_id":"m1","eleve_id":"e1","majeur":false,"interne_ce_soir":true,"confidentiel":false,
        "joignables":[{"personne_id":"p1","nom":"Durand Anne","relation":"mère","titulaire":true,"telephone":"06 01 02 03 04","telephone_2":null,"peut_recuperer":true},
          {"personne_id":"p2","nom":"Petit Luc","relation":"voisin","titulaire":false,"telephone":null,"telephone_2":"02 35 00 00 00","peut_recuperer":false}],
        "interdites":[{"personne_id":"p3","nom":"Durand Max"}],"interdiction_non_nominative":false,
        "appels":[{"personne_id":"p1","resultat":"messagerie","appele_le":"2026-12-05T09:20:00Z"}],"rappel_demande":false,
        "presentations_refusees":0,"remise":null,"consigne":null}"""

    private fun famille(majeur: Boolean = false, confidentiel: Boolean = false, interne: Boolean = false, peut: Boolean = true) = FamilleSante(
        "m1", "e1", majeur = majeur, confidentiel = confidentiel, interneCeSoir = interne,
        joignables = listOf(JoignableSante("p1", "Anne", telephone = "06", peutRecuperer = peut)),
    )

    @Test
    fun la_fiche_se_decode_et_les_numeros_sont_composables() = runTest {
        val s = FauxServeur(mapOf("GET /sante/mouvements/m1/famille" to ReponseHttp(200, vue)))
        val f = client(s).familleSante("m1")
        assertEquals(listOf("06 01 02 03 04"), FamilleRemise.numeros(f.joignables[0]))
        assertEquals(listOf("02 35 00 00 00"), FamilleRemise.numeros(f.joignables[1]))
        assertEquals("Durand Max", f.interdites.single().nom)
        assertEquals(listOf("famille", "transport_famille", "internat"), FamilleRemise.modes(f))
        assertEquals("tel:0601020304", QuiAppeler.lienTel(f.joignables[0].telephone!!))
    }

    @Test
    fun les_ecritures_envoient_les_bons_corps() = runTest {
        val s = FauxServeur(mapOf(
            "POST /sante/mouvements/m1/famille/appels" to ReponseHttp(200, vue),
            "POST /sante/mouvements/m1/famille/information" to ReponseHttp(200, """{"nouvelle":true}"""),
            "POST /sante/mouvements/m1/remise" to ReponseHttp(200, """{"id":"m1","eleve_id":"e1","issue":"domicile"}"""),
            "POST /sante/mouvements/m1/remise/refus" to ReponseHttp(201, """{"id":"r1","consigne":"Appelez la direction."}"""),
        ))
        val c = client(s)
        c.noterAppelFamille("m1", AppelFamilleBody("p1", "joint"), "k1")
        assertTrue(s.recues.last().corps!!.contains("\"personne_id\":\"p1\""))
        assertTrue(s.recues.last().corps!!.contains("\"resultat\":\"joint\""))
        assertTrue(c.informerFamille("m1", AccordMajeurBody(), "k2").nouvelle)
        assertEquals("domicile", c.remettreEleveSante("m1", FamilleRemise.corpsRemise("famille", "p1", true, false), "k3").issue)
        assertTrue(s.recues.last().corps!!.contains("\"preuve\":\"remis_a\""))
        assertTrue(s.recues.last().corps!!.contains("\"piece_controlee\":true"))
        assertEquals("r1", c.refuserPresentation("m1", PresentationBody(cause = "inconnue"), "k4").id)
        assertFalse(s.recues.last().corps!!.contains("personne_id"))
    }

    @Test
    fun majeur_et_confidentiel_bornent_le_contact() {
        assertTrue(FamilleRemise.contactPermis(famille(), false))
        assertFalse(FamilleRemise.contactPermis(famille(majeur = true), false))
        assertTrue(FamilleRemise.contactPermis(famille(majeur = true), true))
        assertFalse(FamilleRemise.contactPermis(famille(confidentiel = true), true))
        assertFalse(FamilleRemise.avisPermis(famille(majeur = true)))
        assertFalse(FamilleRemise.avisPermis(famille(confidentiel = true)))
    }

    @Test
    fun la_remise_exige_personne_piece_et_accord() {
        assertNotNull(FamilleRemise.erreurRemise(famille(), "famille", null, true, false))
        assertNotNull(FamilleRemise.erreurRemise(famille(), "famille", "p1", false, false))
        assertNull(FamilleRemise.erreurRemise(famille(), "famille", "p1", true, false))
        assertNotNull(FamilleRemise.erreurRemise(famille(majeur = true), "famille", "p1", true, false))
        assertNotNull(FamilleRemise.erreurRemise(famille(), "majeur_seul", null, false, false))
        assertNull(FamilleRemise.erreurRemise(famille(majeur = true), "majeur_seul", null, false, false))
        assertNull(FamilleRemise.erreurRemise(famille(interne = true), "internat", null, false, false))
        assertTrue(FamilleRemise.modes(famille(peut = false)).isEmpty())
        assertEquals(RemiseSanteBody("internat"), FamilleRemise.corpsRemise("internat", "p1", true, true))
        assertEquals("piece_absente", FamilleRemise.presentation(JoignableSante("p1", "A", peutRecuperer = true)).cause)
        assertEquals("non_autorisee", FamilleRemise.presentation(JoignableSante("p1", "A")).cause)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "sante_famille",
            mapOf(
                "famille" to { c -> c.familleSante("m1") },
                "appel" to { c -> c.noterAppelFamille("m1", AppelFamilleBody("00000000-0000-0000-0000-000000000201", "joint"), "k") },
                "rappel" to { c -> c.demanderRappelFamille("m1", AccordMajeurBody(), "k") },
                "information" to { c -> c.informerFamille("m1", AccordMajeurBody(), "k") },
                "remise" to { c -> c.remettreEleveSante("m1", FamilleRemise.corpsRemise("famille", "00000000-0000-0000-0000-000000000201", true, false), "k") },
                "refus" to { c -> c.refuserPresentation("m1", PresentationBody(cause = "inconnue"), "k") },
            ),
        )
    }
}
