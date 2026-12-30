package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Aide et état du service (socle 28, MS9 et MS10) : règles d'écran et contrat. */
class AideTest {
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun tous_les_profils_ont_l_aide() {
        for (r in listOf("parent", "eleve", "prof", "compta")) assertTrue(Capacites.espacePour(me(r), emptyList()).contient(Aide.MODULE), r)
    }

    @Test
    fun chaque_ecran_relie_a_l_aide_existe() {
        val connus = RegistreModules.declarations.map { it.module.name }.toSet()
        assertEquals(38, connus.count { Aide.ecranWeb(it) != null }, "un nom d'écran a changé")
        assertNull(Aide.ecranWeb("INCONNU"))
    }

    @Test
    fun recherche_encodee_et_bornee() {
        assertEquals("/aide/recherche?q=o%C3%B9%20payer%20%3F", Aide.chemin(" où payer ? "))
        assertEquals("/aide/recherche?ecran=%2Fweb%2Fappel", Aide.chemin("", "/web/appel"))
        assertEquals("/aide/recherche?q=".length + 200, Aide.chemin("x".repeat(500)).length)
    }

    @Test
    fun etats_dits_en_clair() {
        val i = IncidentService("i", "Panne", "avis_absence", "panne", "2027-01-11T08:10:00Z", "2027-01-11T08:40:00Z")
        assertEquals("Panne · Avis d'absence · depuis le 11/01/2027 à 09:10, rétabli le 11/01/2027 à 09:40", Aide.detail(i))
        assertNull(Aide.avis(null))
        assertNull(Aide.avis(AvisNonPartis(0, 12)))
        assertEquals("1 avis d'absence n'est pas parti aujourd'hui : appelez la famille.", Aide.avis(AvisNonPartis(1, 12)))
        assertTrue(Aide.avis(AvisNonPartis(3, 12))!!.startsWith("3 avis"))
        assertEquals("1 sur 2 lues", Aide.avancement(listOf(FicheAide("a", lue = true), FicheAide("b"))))
        assertEquals("nouveautes.2026.12", Aide.codeNouveaute("2026.12"))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "aide",
            mapOf(
                "aide" to { c ->
                    val a = c.aide()
                    assertEquals(listOf(true, false), a.parcours.map { it.lue })
                    assertEquals("2026.12", a.nouveautes.single().version)
                },
                "recherche" to { c -> assertEquals("justifier", c.chercherAide("justifier").single().code) },
                "suivi" to { c -> c.marquerAide("appel") },
                "etat_service" to { c ->
                    val e = c.etatService()
                    assertEquals("Courriels", Aide.composant(e.enCours.single().composant))
                    assertTrue(e.peutAlerter && e.avis!!.eleves.single().classe == "5e B" && e.maintenances.size == 1 && e.passes.single().finLe != null)
                },
                "etat_service_alerte" to { c -> c.reglerAlerteService(true) },
            ),
        )
    }
}
